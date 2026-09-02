---
feature: aioson-audiotext
classification: MEDIUM
feature_completeness: required
product_scope: approved
prd_ready: approved
sheldon_review: approved
prototype: .aioson/briefings/aioson-audiotext/prototype.html
prototype_status: current
prototype_feature: aioson-audiotext
identity: null
identity_status: none
---

# PRD — AIOSON AudioText

## Vision

O AIOSON AudioText é uma central desktop pessoal que reduz a distância entre pensar, falar, obter texto reutilizável e reencontrá-lo depois. Dois gestos rápidos — capturar uma ideia por voz e explicar o texto atual do clipboard — alimentam uma biblioteca local única, mantendo fonte, edição humana e conteúdo gerado claramente distinguíveis.

O primeiro release é Windows 11 first, standalone e local-first, com núcleo em Rust. Ele funciona sem AIOSON Play, conta ou nuvem; rede é necessária somente quando o usuário escolhe um provider externo, com destino e consentimento explícitos.

## Problem and users

O usuário principal é uma pessoa trabalhando sozinha na própria máquina, especialmente enquanto programa, usa terminais, lê documentação ou alterna entre tarefas. Digitar uma ideia interrompe o raciocínio; gravar áudio genérico cria material difícil de pesquisar e reutilizar. Textos copiados, por sua vez, exigem montar prompts e alternar entre ferramentas para receber uma explicação e ouvi-la.

O produto precisa unir velocidade e confiança: captura ambígua, transcrição que apaga a fonte, classificação automática opaca, envio silencioso de clipboard e retenção indefinida de áudio invalidam o valor mesmo quando o caminho feliz funciona.

## Feature Capability Map

| CAP | Promised outcome | Actor / trigger | Scope decision | Rationale |
|---|---|---|---|---|
| CAP-AAT-standalone | Usar um utilitário desktop residente, acionável por tray ou atalhos, sem depender do Play | usuário local abre o app ou aciona um atalho | required | Preserva PROM-001, PROM-012 e PROM-013 e a decisão F2/F8 |
| CAP-AAT-capture | Falar uma ideia, revisar o texto e copiar, inserir no campo anterior e/ou salvar sem abrir a biblioteca | usuário aciona Capturar ideia | required | Fecha o primeiro job principal e PROM-002/PROM-003 |
| CAP-AAT-library | Guardar textos locais com proveniência e ciclo de vida recuperável | usuário salva uma captura, explicação ou texto manual | required | Concretiza a central/diário confirmada em F1 e PROM-004 |
| CAP-AAT-organize | Reencontrar ideias por busca, filtros, coleções e tags, com sugestões reversíveis | usuário organiza ou procura a memória | required | Fecha PROM-005 sem antecipar board ou automação opaca |
| CAP-AAT-explain | Ler uma vez o clipboard, gerar e mostrar uma explicação humana sem tratar o conteúdo como comando | usuário aciona Explicar clipboard | required | Preserva PROM-007, PROM-008 e PROM-009 com F4 |
| CAP-AAT-speak | Ouvir a explicação em pt-BR e controlar o playback sem perder o texto em caso de falha | usuário escolhe Reproduzir | required | Preserva PROM-010 e torna PROM-011 um gate verificável |
| CAP-AAT-providers | Configurar, consentir e recuperar STT, LLM e TTS com fronteiras e destino visíveis | usuário abre Configurações ou encontra provider indisponível | required | Materializa F3 e mantém o app standalone/local-first |
| CAP-AAT-data | Controlar retenção de áudio, segredos, exclusão e backup restaurável | usuário salva, mantém, exclui, exporta ou restaura | required | Evita perda e exposição silenciosa em uma memória local |
| CAP-AAT-experience | Percorrer as telas, estados e interações do protótipo com rapidez, teclado e acessibilidade | qualquer fluxo visível | required | Preserva PROM-012 e o protótipo aprovado em F7 |

## Source Coverage

| Promise | Product decision | Binding refinement decision | CAP / AC | Rationale |
|---|---|---|---|---|
| PROM-001 | required | F2 `windows-first` | CAP-AAT-standalone; AC-AAT-standalone-01 | Desktop standalone com núcleo Rust confirmado pelo owner e contexto reparado |
| PROM-002 | required | F5 `toggle-default`; F6 `discard-with-keep` | CAP-AAT-capture; AC-AAT-capture-01, AC-AAT-capture-03, AC-AAT-data-01 | Voz vira texto editável pelo caminho rápido, com gravação toggle e retenção somente por Keep explícito |
| PROM-003 | required | — | CAP-AAT-capture; AC-AAT-capture-04, AC-AAT-capture-07, AC-AAT-capture-08 | Copy e Copy & Save entregam o texto final ao clipboard; Inserir reutiliza esse texto para o destino que tinha foco, com fallback copiável |
| PROM-004 | required | F1 `library-core` | CAP-AAT-library; AC-AAT-library-01, AC-AAT-library-03 | Biblioteca local única é o núcleo aprovado |
| PROM-005 | required | — | CAP-AAT-organize; AC-AAT-organize-01, AC-AAT-organize-03 | Busca, filtros, coleções, tags e sugestões opt-in fecham a forma aprovada |
| PROM-006 | deferred | — | — | F1 adiou workspace/board; uma visão futura deverá reutilizar as mesmas ideias, sem novo silo |
| PROM-007 | required | F4 `first-use-trusted-mode` | CAP-AAT-explain; AC-AAT-explain-01, AC-AAT-explain-02 | Segundo atalho configurável lê o snapshot atual do clipboard sob consentimento ligado ao provider |
| PROM-008 | required | — | CAP-AAT-explain; AC-AAT-explain-03 | Endpoint LLM compatível gera explicação sob instrução fixa e sem ferramentas |
| PROM-009 | required | — | CAP-AAT-explain; AC-AAT-explain-04 | Explicação textual aparece separada da fonte e pode ser copiada/salva |
| PROM-010 | required | — | CAP-AAT-speak; AC-AAT-speak-01, AC-AAT-speak-02 | Explicação pode ser ouvida e controlada em pt-BR |
| PROM-011 | required | F3 `hybrid-local-first` | CAP-AAT-speak, CAP-AAT-providers; AC-AAT-speak-03, AC-AAT-providers-03 | Kokoro-82M pt-BR é preferência sujeita a spike; um fallback externo entra somente se ele falhar no gate |
| PROM-012 | required | F7 `accept-intent-first` | CAP-AAT-standalone, CAP-AAT-experience; AC-AAT-standalone-03, AC-AAT-experience-05 | Atalhos, overlays, estados e direção intent-first preservam a experiência clean e rápida |
| PROM-013 | required | F8 `legacy-recommendation` | CAP-AAT-standalone; AC-AAT-standalone-01 | `manifest.json` mantém `play_integration: false`; nenhum contrato Play é aplicado |

## Current System Fit

| CAP | Existing behavior / evidence | Fit decision | Required product delta |
|---|---|---|---|
| CAP-AAT-standalone | `src-tauri/src/desktop.rs`, `src-tauri/src/lib.rs` e `src-tauri/tauri.conf.json` já entregam shell Tauri, tray, instância única, dois atalhos globais e recuperação da janela; `src-tauri/tests/desktop_shell.rs` cobre a fronteira, mas o smoke instalado permanece pendente | extend | Preservar o shell standalone e comprovar tray, atalhos e foco pelo aplicativo instalado |
| CAP-AAT-capture | `src-tauri/src/desktop.rs` abre o fluxo trazendo a janela do AudioText para frente; `src-tauri/src/lib.rs` copia o texto final e encerra o fluxo; `src/features/capture/CaptureOverlay.tsx` oferece Copy, Save e Copy & Save, mas nenhum deles preserva ou restaura o campo externo que tinha foco | extend | Preservar captura, revisão, Copy/Save e acrescentar Inserir explícito no destino anterior, com fallback seguro para clipboard |
| CAP-AAT-library | `src-tauri/src/storage/library.rs`, `src/features/library/LibraryWorkspace.tsx` e `src-tauri/tests/library_lifecycle.rs` implementam biblioteca SQLite, edição, proveniência e ciclo de vida recuperável; o smoke real ainda está pendente | extend | Preservar o ciclo de vida implementado e comprová-lo no aplicativo normal |
| CAP-AAT-organize | `src-tauri/src/storage/search.rs`, `src-tauri/src/suggestions.rs` e `src/features/organize/Organization.tsx` implementam filtros, coleções, tags e propostas reversíveis; testes Rust/React existem | extend | Preservar organização determinística e validar os fluxos completos na janela real |
| CAP-AAT-explain | `src-tauri/src/explain.rs`, `src-tauri/src/providers/llm.rs` e `src/features/explain/ExplainOverlay.tsx` implementam snapshot único, consentimento, geração e recuperação; `src-tauri/tests/llm_boundary.rs` cobre a fronteira adversarial | extend | Preservar o limite externo e comprovar o gesto real com provider configurado |
| CAP-AAT-speak | `src-tauri/src/providers/tts.rs` implementa contrato, segmentação e degradação; `src/features/speak/AudioPlayer.tsx` preserva Copy/Save sem fingir playback, pois o gate pt-BR ainda não aprovou um motor | extend | Concluir o gate pt-BR e somente então habilitar transporte real e smoke de playback |
| CAP-AAT-providers | `src-tauri/src/model_store.rs`, `src-tauri/src/settings.rs` e `src/features/settings/SettingsPage.tsx` implementam download verificado, keyring, consentimento, status e recuperação; testes de gestão existem | extend | Preservar as fronteiras implementadas e validar instalação/recuperação no ambiente real |
| CAP-AAT-data | `src-tauri/src/storage/{transactions,audio,backup}.rs`, `src-tauri/src/observability.rs` e `src/features/settings/DataSettings.tsx` implementam Keep, transações, export/restore e logs sem conteúdo | extend | Preservar atomicidade/privacidade e concluir smoke de filesystem, backup e restore |
| CAP-AAT-experience | `src/components/SystemFeedback.tsx`, `src/styles/app.css` e os testes `accessibility`, `performance` e `prototype-contract` implementam feedback, reduced motion, responsividade e budgets; titlebar própria e smoke visual real permanecem pendentes | extend | Concluir os deltas visuais pendentes e provar o contrato no aplicativo Tauri, não apenas na camada React |

## MVP scope

- Windows 11 first, usuário único local, processo residente em tray e janela principal de biblioteca/Settings.
- Instância única por perfil local: uma segunda abertura traz a instância existente para frente, sem registrar outro tray, atalhos ou workers de provider.
- Atalhos iniciais remapeáveis: `Ctrl+Alt+G` para capturar e `Ctrl+Alt+E` para explicar; falha ou conflito nunca remove o acesso pelo tray. **Decisão do owner em 2026-08-10:** o default de captura saiu de `Ctrl+Shift+Space` porque o AIOSON Capture, residente na mesma máquina, já registra `Ctrl+Shift+Space`, `Ctrl+Shift+4` e `Ctrl+Shift+5`; dois residentes disputando um acelerador fazem um deles nunca disparar. A família `Ctrl+Alt+*` é agora exclusiva do AudioText (G de gravar, E de explicar).
- Um único fluxo rápido pode estar ativo. Repetir o mesmo gesto traz o overlay atual para frente; acionar o outro traz o job corrente com orientação para concluir ou cancelar e nunca inicia gravação ou envio em paralelo.
- Captura toggle com Recording, duração, nível, Stop e Cancel. O limite inicial é cinco minutos, visível durante a gravação; ao atingi-lo, o app encerra com segurança e segue para transcrição.
- Whisper local multilíngue como STT principal, com modelo baixado somente após consentimento e texto pt-BR como resultado esperado.
- Resultado com transcrição bruta preservada, texto final editável, Copy, Inserir no campo anterior, Save, Copy & Save, Retry, gravar novamente e Discard. Inserir exige ação explícita depois da revisão e nunca envia Enter.
- Save de voz/clipboard cria localmente um título inicial editável a partir da primeira linha não vazia, limitado ao teto de título; se não houver texto utilizável, usa origem + data/hora. Sugestão por LLM permanece separada e nunca é aplicada sem aceite.
- Biblioteca local com item manual, lista por recentes, detalhe, edição, Copy, archive, lixeira, restore e exclusão permanente confirmada.
- Busca textual e filtros por origem, data, coleção e tag; coleções criáveis/renomeáveis/arquiváveis/restauráveis; tags criadas/aplicadas/removidas no item.
- Sugestões opt-in de título, coleção e tags; aceitar ou rejeitar uma sugestão nunca move, oculta, arquiva ou exclui uma ideia.
- Clipboard lido somente pelo gesto; preview/consentimento no primeiro uso de cada provider externo; trusted mode por provider, explícito e reversível.
- Um endpoint LLM compatível configurado pelo usuário gera apenas texto; fonte e explicação derivada permanecem separadas.
- Playback pt-BR com Play/Pause/Stop. Kokoro-82M standalone é o candidato primário; um único fallback externo é permitido somente se o spike reprovar qualidade, latência, licença ou operação.
- Settings para atalhos, microfone, STT, LLM, TTS, credencial, modelos, privacidade, uso de disco, backup e restore.
- Áudio temporário em memória; após transcrição bem-sucedida, só é persistido quando o usuário escolhe Keep no resultado/item. Não existe retenção global automática por prazo no V1.

## Trust and data boundaries

- Não há login, tenant, colaboração ou recurso pertencente a outro usuário; ownership/IDOR e rate limit de autenticação são não aplicáveis ao V1.
- Entradas não confiáveis: áudio, clipboard, texto manual, URL/modelo do provider e pacote de backup. Todas possuem tipo e limite validados na fronteira do aplicativo.
- Limites iniciais: captura de até cinco minutos; clipboard de 1 a 20.000 caracteres Unicode; resposta textual externa de 1 a 100.000; título de 1 a 200; texto de ideia de 1 a 100.000; coleção de 1 a 80; até 20 tags por item, cada uma de 1 a 40 caracteres; URL até 500 e identificador de modelo até 200.
- Endpoint remoto aceita HTTPS; HTTP é permitido somente para loopback. Redirecionamentos não podem escapar desse contrato.
- Credenciais ficam no chaveiro do sistema. Banco, backup, clipboard de diagnóstico, logs e mensagens de erro nunca recebem o segredo.
- Texto copiado é delimitado como dado sob instrução fixa. Ele não autoriza ferramentas, comandos, alteração de Settings, acesso a arquivos ou execução autônoma.
- Resposta externa também é entrada não confiável: aparece como texto inerte, sem HTML/script ativo, abertura automática de links ou execução, e excesso de tamanho falha sem salvar conteúdo parcial.
- Trusted mode fica vinculado à identidade e ao destino efetivo do provider. Alterar provider, endpoint ou modelo, ou revogar o provider, desativa o modo e exige novo consentimento antes do próximo envio.
- Áudio sintetizado para playback é temporário, não vira áudio Keep da ideia, não entra em backup/log e é removido ao fechar o fluxo ou reiniciar o app; Stop apenas volta a posição ao início enquanto o resultado permanece aberto.
- Texto, tags, coleções e filtros entram em consultas locais apenas como valores; aspas, curingas e metacaracteres são dados literais e nunca instruções capazes de alterar a biblioteca.
- O pacote de backup é entrada local, não upload: versão, estrutura, tamanhos e conteúdo são validados antes de qualquer mutação.
- Trusted mode deixa explícito que Cancel pode interromper trabalho local, mas não desfaz conteúdo já transmitido ao provider.
- O backup portátil do V1 não possui criptografia própria e nunca é enviado automaticamente; antes de exportar, a UI avisa que o arquivo pode conter texto e áudio legíveis e que excluir uma ideia depois não remove cópias já exportadas.
- O destino de Inserir é metadado local e efêmero do fluxo: identidade de janela/processo/controle não é persistida, incluída em backup nem registrada com título, texto ou caminho nos logs. Identificadores obsoletos ou reciclados são rejeitados antes de qualquer entrada sintetizada.

## Out of scope

- AIOSON Play como runtime, conta, requisito, ProductBridge obrigatório ou destino automático.
- Workspace, board/Kanban, colunas, cards duplicados ou drag-and-drop como modelo do V1.
- Sync em nuvem, colaboração, times, comentários, permissões multiusuário e aplicativo móvel.
- macOS e Linux na primeira entrega validada.
- Monitoramento contínuo do clipboard, gravação sempre ativa, wake word ou push-to-talk.
- STT remoto no caminho do V1; múltiplos providers por categoria; roteamento automático entre providers.
- LLM local embutida, agentes autônomos, ferramentas, execução de instruções copiadas ou modificação automática da biblioteca.
- Reuniões longas, diarização, importação extensa de mídia, editor de áudio e clonagem de voz.
- Busca semântica, embeddings, clusters, ideias relacionadas, filtros salvos e sínteses periódicas.
- Hard delete de coleção e gestão global de rename/merge/delete de tags; itens continuam gerenciáveis individualmente.
- Criptografia por senha do pacote de backup; o V1 depende da proteção do destino/volume escolhidos pelo usuário e torna esse limite visível.
- Inserção automática sem revisão/confirmação, envio de Enter ou outros atalhos ao destino e tentativa de contornar isolamento de integridade do Windows para escrever em aplicativos elevados.

## User flows

### 1. Primeiro uso e prontidão

1. O app abre na biblioteca ou no tray e informa o que está pronto, ausente ou degradado.
2. O usuário confirma microfone e atalhos e escolhe instalar o modelo STT após ver tamanho, origem e destino local.
3. Para LLM externa, informa endpoint/modelo e guarda a credencial no chaveiro; um teste mostra sucesso ou erro acionável sem revelar segredo.
4. O TTS só aparece como pronto após o provider pt-BR passar seu gate e estar disponível.

### 2. Capturar, copiar e salvar

1. O atalho ou tray abre o overlay e inicia uma captura toggle com estado inequívoco.
2. Stop transcreve; Cancel descarta sem criar ideia ou manter áudio. Falha mostra causa e Retry/Discard.
3. O resultado separa transcrição bruta do texto final editável e permite marcar Keep antes de persistir o áudio.
4. Copy copia e encerra sem salvar; Save persiste uma única ideia com título local determinístico e abre o detalhe; Copy & Save só altera o clipboard após a mesma persistência ter sucesso.
5. Inserir primeiro copia o texto final, valida que a janela e o controle registrados quando o gesto começou ainda são o mesmo destino, devolve o foco e cola uma única vez, sem enviar Enter nem salvar. Se o destino fechou, foi substituído, é campo de senha ou recusou foco/entrada, nenhuma colagem é enviada a outro controle: o overlay permanece recuperável, informa a falha e mantém o texto no clipboard para colagem manual.

### 3. Reencontrar e gerir a memória

1. A biblioteca lista ideias recentes e oferece busca e filtros determinísticos.
2. O usuário abre o detalhe, edita título/texto/coleção/tags, copia ou altera o ciclo de vida.
3. Archive mantém o item recuperável; lixeira permite restore; exclusão permanente exige confirmação e remove eventual áudio mantido.
4. Coleções podem ser arquivadas/restauradas sem arquivar ou apagar suas ideias.

### 4. Explicar e ouvir o clipboard

1. O atalho lê o clipboard uma única vez e valida tipo/tamanho.
2. No primeiro uso do provider, mostra o snapshot e o destino antes do envio. Se trusted mode estiver ativo, inicia a geração imediatamente, mantendo destino/estado visíveis e Cancel disponível enquanto a requisição puder ser interrompida; a interface avisa que dados já enviados não podem ser recolhidos.
3. A explicação aparece rotulada como gerada, ao lado da fonte preservada; o usuário pode regenerar, copiar, salvar ou reproduzir.
4. Falha/cancelamento da LLM preserva a fonte; falha de TTS preserva a explicação textual e oferece recuperação.

### 5. Backup e restore

1. Exportar avisa que o pacote é legível e cria um arquivo versionado com todos os itens ainda não excluídos permanentemente, seus estados, relações e somente os áudios marcados Keep; credenciais, providers, trusted mode, atalhos, modelos, caches e logs ficam de fora.
2. Restaurar primeiro mostra versão e contagens. Em instalação vazia, reconstitui a biblioteca; com dados existentes, adiciona IDs novos, ignora registros idênticos e relata como conflito qualquer ID existente com conteúdo divergente, sem sobrescrevê-lo.
3. Pacote inválido, incompatível ou sem espaço não altera a biblioteca atual.

## Success metrics

As metas abaixo são hipóteses de aceitação, não desempenho já comprovado:

- Pelo menos 90% dos participantes do piloto concluem voz → texto → Copy, Inserir ou Save sem abrir ajuda.
- Pelo menos 90% reencontram uma ideia conhecida por busca/filtro em até 30 segundos.
- Pelo menos 80% avaliam a explicação como mais clara que a fonte sem identificar distorção material; regenerações e correções são medidas.
- p95 warm entre atalho e overlay visível de até 250 ms no perfil Windows 11 de referência.
- p95 entre Stop e texto editável de até 15 segundos para capturas de até 60 segundos no perfil de referência.
- p95 entre confirmação e explicação textual de até 30 segundos quando o provider configurado está saudável; timeout/falha deve permanecer acionável.
- p95 entre Play e primeiro áudio de até 3 segundos no provider local aprovado; fallback externo registra sua própria meta antes da liberação.
- 100% dos testes de cancelamento, crash durante persistência, exclusão e restore preservam os invariantes declarados, sem item íntegro falso nem perda silenciosa.
- Zero áudio, texto, clipboard ou credencial em logs e telemetria local de produção.

## Prototype contract

- status: current
- feature: aioson-audiotext
- prototype: .aioson/briefings/aioson-audiotext/prototype.html
- manifest: .aioson/briefings/aioson-audiotext/prototype-manifest.md
- identity: none
- binding screens: tray/launcher, captura, resultado, compreensão, biblioteca, detalhe, arquivo, lixeira, coleções e Settings.
- binding interactions: todos os `capture.*`, `explain.*`, `idea.*`, `collection.*`, `tag.edit`, gestão de providers, conflito de hotkey, privacidade, export e navegação por teclado enumerados no manifesto aprovado.
- approved deviations:
  - remover a opção global de retenção por sete dias mostrada no mock; F6 vincula descarte padrão com Keep explícito por item;
  - em trusted mode, iniciar o envio após o atalho sem nova confirmação, mantendo destino e estado visíveis; isso aplica F4;
  - acrescentar Restore ao lado de Export em Settings, pois backup só satisfaz a fonte quando é recuperável;
  - os badges `Alt+1`/`Alt+2` do mock exibem os atalhos efetivamente configurados, cujos defaults do V1 são `Ctrl+Alt+G` e `Ctrl+Alt+E`;
  - o V1 acrescenta tema claro/escuro/sistema, ausente do protótipo, com `system` como default; o protótipo permanece o contrato do tema claro e é contra ele que o gate de fidelidade da Phase 5 compara. Decisão do owner em 2026-08-10;
  - a janela usa titlebar própria em vez da decoração nativa do Windows, absorvendo minimizar/maximizar/fechar e a navegação principal. Decisão do owner em 2026-08-10; detalhamento na Phase 5 do plano de implementação.
  - quando uma ideia de voz possui áudio Keep, o detalhe acrescenta um player compacto da fonte original; o inventário aprovado exige reprodução do áudio retido, embora o mock mostre somente o toggle de retenção.
  - o resultado de captura acrescenta a ação explícita `Inserir no campo anterior`, ausente do mock, para cumprir a decisão do owner de 2026-08-15; ela preserva a revisão e degrada para clipboard quando o Windows não permite restaurar o destino.
- excluded historical references: none.

## Visual identity

- identity: none
- status: none
- reason: o owner aprovou em F7 a direção intent-first do manifesto sem extrair `identity.md` nem escolher `design_skill`.
- binding direction: caderno técnico claro; tinta escura; azul para compreensão/organização; coral somente para voz/gravação; trilho do pensamento e marcas de proveniência; listas editoriais em vez de mosaico genérico de cards.
- anti-goals: dashboard genérico de IA, neon/glow, gradientes decorativos, editor profissional de áudio e organização automática opaca.

## Open questions

- blocking: none.
- Engineering/Planner: escolher a casca desktop, integração/variante Whisper, installer, assinatura e atualização sem alterar o comportamento aprovado.
- Engineering/QA: fixar o perfil de hardware de referência e validar os budgets de latência, RAM, disco e idle.
- Engineering/Product: executar o spike Kokoro-82M com vozes/G2P pt-BR; se reprovar qualidade, latência, licença ou operação, selecionar um único fallback externo com consentimento equivalente.
- Engineering/Planner: concretizar o primeiro adapter LLM compatível dentro do endpoint/modelo configurável, sem fixar fornecedor como requisito de produto.

## Acceptance Criteria

| AC | CAP | Observable behavior | Evidence |
|---|---|---|---|
| AC-AAT-standalone-01 | CAP-AAT-standalone | O aplicativo normal instala e abre no Windows 11, mantém `play_integration: false` e permite captura local, biblioteca e Settings com o Play fechado e sem conta | smoke no app instalado com Play/rede indisponíveis |
| AC-AAT-standalone-02 | CAP-AAT-standalone | Fechar a janela mantém o app no tray; tray abre biblioteca, captura, explicação, status e Exit; Exit encerra gravação pendente com confirmação | smoke real de janela/tray + teste de estado |
| AC-AAT-standalone-03 | CAP-AAT-standalone | Os dois atalhos têm defaults distintos, podem ser remapeados, detectam conflito/registro negado e deixam o mesmo fluxo acessível pelo tray | teste Windows com conflito + smoke em terminal |
| AC-AAT-standalone-04 | CAP-AAT-standalone | Abrir o aplicativo novamente traz a instância existente e seu fluxo atual para frente, sem duplicar tray, atalhos, captura, provider ou escrita local | teste de duas inicializações + smoke no app instalado |
| AC-AAT-capture-01 | CAP-AAT-capture | Acionar Capturar inicia uma gravação toggle com Recording, microfone, duração, nível, Stop e Cancel visíveis; nenhuma captura inicia silenciosamente | smoke hotkey → overlay → estado real |
| AC-AAT-capture-02 | CAP-AAT-capture | Cancel descarta buffer e job sem criar ideia; atingir cinco minutos encerra a captura com segurança e inicia transcrição, sem gravação oculta posterior | testes de relógio/buffer + smoke de cancel/limite |
| AC-AAT-capture-03 | CAP-AAT-capture | Stop produz transcrição bruta somente leitura e texto final editável via STT local; editar o final não altera a fonte | integração com microfone/modelo + inspeção persistida |
| AC-AAT-capture-04 | CAP-AAT-capture | Copy copia somente o texto final sem salvar; Save persiste e abre o detalhe; Copy & Save persiste antes de alterar o clipboard e mantém resultado/clipboard anterior se falhar | testes de clipboard/persistência + smoke das três ações |
| AC-AAT-capture-05 | CAP-AAT-capture | Retry reutiliza o áudio temporário enquanto o resultado/erro está aberto; Discard e fechar confirmado removem o buffer; falha ou saída do app não deixa áudio oculto | testes de retry, descarte, erro e encerramento |
| AC-AAT-capture-06 | CAP-AAT-capture | Permissão negada, device perdido, silêncio, modelo ausente/corrompido, timeout e falha de escrita mostram causa e ação válida sem item parcial apresentado como íntegro | matriz negativa com dispositivos/modelo simulados e app real |
| AC-AAT-capture-07 | CAP-AAT-capture | Ao acionar Capturar a partir de um controle externo editável, o resultado revisado oferece Inserir; somente essa ação explícita copia o texto final, devolve o foco ao mesmo destino registrado, cola exatamente uma vez e fecha o fluxo sem salvar, enviar Enter ou qualquer outro atalho; ativações repetidas enquanto a tentativa está em andamento não duplicam a colagem | teste focado da fronteira Windows + smoke em editor, navegador e terminal |
| AC-AAT-capture-08 | CAP-AAT-capture, CAP-AAT-data | Antes de colar, o app confirma que janela, processo e controle ainda correspondem ao destino registrado; sem destino externo editável a ação fica indisponível, e destino ausente/substituído, campo de senha, aplicativo elevado ou recusa de foco/entrada nunca redireciona texto a outro controle, mantém o texto no clipboard e deixa o overlay recuperável com orientação para colagem manual; falha ao escrever o clipboard aborta antes de trocar o foco e preserva o texto revisado no overlay; metadados do destino são efêmeros e logs/backup não recebem título, texto ou caminho do app externo | testes de alvo ausente/obsoleto/protegido/bloqueado, clipboard falho e scan de logs/backup + smoke com destino fechado, troca de foco e aplicativo elevado |
| AC-AAT-library-01 | CAP-AAT-library | Salvar por voz, clipboard ou criação manual produz uma Idea local listada por recência, com origem e datas visíveis; voz/clipboard recebem título local editável pela primeira linha não vazia ou fallback origem + data/hora, sem aplicar sugestão LLM | integração de três entradas + reload do app |
| AC-AAT-library-02 | CAP-AAT-library | O detalhe permite editar título, texto final, coleção e tags e copiar o texto, preservando transcrição bruta ou fonte do clipboard separada | teste de edição/proveniência + smoke do detalhe |
| AC-AAT-library-03 | CAP-AAT-library | Archive remove do foco e mantém recuperável; lixeira permite restore; exclusão permanente exige confirmação e remove texto, relações e áudio mantido | testes de ciclo de vida + reload/crash smoke |
| AC-AAT-library-04 | CAP-AAT-library | Biblioteca vazia, loading, erro, item ausente, arquivo vazio e lixeira vazia têm estado específico e caminho de recuperação | automação de estados + inspeção visual |
| AC-AAT-library-05 | CAP-AAT-library | Valores fora dos limites declarados são rejeitados na fronteira do app com mensagem acionável e sem persistência parcial | testes negativos de tipo, tamanho e Unicode |
| AC-AAT-organize-01 | CAP-AAT-organize | Busca encontra título, texto final, fonte e tags; filtros por origem, data, coleção e tag combinam-se e um recorte vazio explica como limpar filtros | teste de consulta combinada + smoke da biblioteca |
| AC-AAT-organize-02 | CAP-AAT-organize | Coleção pode ser criada, listada, renomeada, arquivada e restaurada; nome duplicado/inválido falha; arquivar coleção não arquiva nem apaga ideias, que continuam pesquisáveis e exibem a associação arquivada até restauração ou reatribuição | testes de lifecycle/referência + smoke de coleções |
| AC-AAT-organize-03 | CAP-AAT-organize | Tags podem ser criadas ao editar, aplicadas/removidas por item e usadas em busca/filtro, respeitando os limites do V1 | testes de metadados + smoke no detalhe |
| AC-AAT-organize-04 | CAP-AAT-organize | Sugestões de título, coleção ou tag são rotuladas, opt-in e corrigíveis; rejeitar não muda o item e aceitar nunca move, oculta, arquiva ou exclui silenciosamente | testes de estado antes/depois + smoke da sugestão |
| AC-AAT-organize-05 | CAP-AAT-organize, CAP-AAT-data | Busca, filtros, títulos, coleções e tags tratam aspas, curingas, Unicode e sintaxe de consulta como valores literais; entradas hostis não executam comandos, alteram outros itens nem quebram a biblioteca | testes de injection/binding + reload e comparação de estado |
| AC-AAT-explain-01 | CAP-AAT-explain | O atalho lê um único snapshot do clipboard; vazio, não textual ou acima de 20.000 caracteres é barrado antes de rede e não ativa monitoramento | testes de clipboard e ausência de chamadas |
| AC-AAT-explain-02 | CAP-AAT-explain | Primeiro uso de cada provider externo mostra snapshot e destino e exige consentimento; trusted mode é reversível, mantém destino/estado visíveis, informa que Cancel não recolhe dados já transmitidos e é desativado ao mudar provider, endpoint ou modelo | testes de consentimento, mudança de destino e revogação + smoke UI |
| AC-AAT-explain-03 | CAP-AAT-explain | A requisição trata a fonte como dado sob instrução fixa e nunca oferece ferramentas, comandos, alteração de Settings ou acesso autônomo ao sistema; a resposta é renderizada como texto inerte, sem HTML/script, navegação ou execução automática | teste adversarial bidirecional + inspeção de boundary/renderização |
| AC-AAT-explain-04 | CAP-AAT-explain | Resposta aparece rotulada como gerada, separada da fonte, e oferece Regenerate, Copy e Save; salvar mantém relação com a fonte | integração LLM + smoke de ações/proveniência |
| AC-AAT-explain-05 | CAP-AAT-explain | Cancel, falta de chave, URL inválida, rede, timeout, rate limit, resposta vazia/inválida/acima de 100.000 caracteres e erro do provider preservam a fonte e apresentam retry ou Settings sem salvar derivado parcial | matriz negativa do provider + smoke de recuperação |
| AC-AAT-explain-06 | CAP-AAT-explain | URL/modelo obedecem aos limites; HTTPS é aceito, HTTP apenas em loopback, e redirects não escapam da política | testes negativos de URL/redirect/limites |
| AC-AAT-speak-01 | CAP-AAT-speak | Play inicia áudio pt-BR da explicação; Pause retoma da posição e Stop encerra/reinicia; nenhuma ação altera fonte ou explicação | integração TTS + smoke de player |
| AC-AAT-speak-02 | CAP-AAT-speak | Texto maior que o limite de uma síntese é segmentado em ordem sem truncamento perceptível; falha em qualquer segmento mantém o texto e oferece retry | teste de texto longo/falha parcial + audição |
| AC-AAT-speak-03 | CAP-AAT-speak | O candidato Kokoro pt-BR passa corpus fixo com prosa, termos técnicos, números e negações e recebe aceite de inteligibilidade do owner; se reprovar qualquer gate, o V1 usa um único fallback externo explicitamente rotulado e consentido antes do primeiro envio | relatório do spike + listening test aprovado |
| AC-AAT-speak-04 | CAP-AAT-speak | Modelo/voz ausente, provider ocupado, sem espaço, corrupção ou playback indisponível degrada somente o áudio; a explicação textual continua utilizável | matriz negativa + smoke de Copy/Save após falha |
| AC-AAT-speak-05 | CAP-AAT-speak, CAP-AAT-data | Áudio sintetizado permanece temporário, nunca é associado como áudio Keep nem incluído em backup/log; Stop volta ao início durante a sessão, e fechar o fluxo ou reiniciar remove o áudio sem afetar fonte ou explicação | inspeção de filesystem/backup + smoke de lifecycle do player |
| AC-AAT-providers-01 | CAP-AAT-providers | Settings mostra para STT/LLM/TTS o destino, status, idioma, modelo/voz, tamanho local e último erro e permite Test/Manage; teste externo usa amostra fixa visível, nunca clipboard ou biblioteca | integração de settings + smoke de estados e ausência de conteúdo do usuário |
| AC-AAT-providers-02 | CAP-AAT-providers | Toda credencial exigida por provider externo do V1 é criada, consultada por presença, substituída e revogada no chaveiro; seu valor nunca volta à UI, banco, backup ou logs | integração com keyring + secret scan/log assertions |
| AC-AAT-providers-03 | CAP-AAT-providers | Download local só começa após consentimento com tamanho/origem; manifest/checksum é verificado; Install, Verify, Repair e Remove têm progresso e recuperação | testes de checksum/corrupção/espaço + smoke de gestão |
| AC-AAT-providers-04 | CAP-AAT-providers | Sem rede/LLM/TTS, captura local e biblioteca continuam funcionais; sem modelo STT, o app orienta instalação sem fingir prontidão; nenhuma recuperação exige Play | smoke de degradação com dependências desligadas |
| AC-AAT-data-01 | CAP-AAT-data | Áudio comum permanece temporário até o resultado; salvar sem Keep o descarta, salvar com Keep o associa ao item e remover Keep/excluir o item apaga o arquivo | testes de retenção e filesystem + reload |
| AC-AAT-data-02 | CAP-AAT-data | Logs e métricas locais registram apenas estados, duração/tamanho agregados e códigos; áudio, texto, clipboard, explicação e credenciais nunca aparecem | inspeção de logs em caminhos feliz/erro + secret/content scan |
| AC-AAT-data-03 | CAP-AAT-data | Export avisa que o pacote é legível e que cópias não acompanham exclusões futuras, nunca faz upload e gera conteúdo versionado com todos os itens não excluídos permanentemente, estados, relações e áudio Keep; exclui segredos, providers, trusted mode, atalhos, modelos, caches e logs; restore vazio reproduz a biblioteca | round-trip export/restore + comparação de conteúdo e exclusões |
| AC-AAT-data-04 | CAP-AAT-data | Restore valida estrutura, versão, limites e caminhos antes de mutar e nunca escreve fora do storage do app; em biblioteca existente adiciona IDs novos, ignora registros idênticos e relata IDs divergentes sem sobrescrever; qualquer falha mantém o estado anterior | testes de pacote corrompido/hostil, conflito, espaço e atomicidade |
| AC-AAT-data-05 | CAP-AAT-data | Crash durante Save, Copy & Save, archive, delete ou restore resulta em estado anterior íntegro ou novo estado íntegro, nunca item parcial apresentado como completo | fault-injection + restart no app normal |
| AC-AAT-data-06 | CAP-AAT-data | No detalhe de uma ideia de voz, áudio marcado Keep pode ser reproduzido/parado como fonte original; remover Keep ou excluir apaga o arquivo antes de confirmar sucesso, e falha de leitura/remoção preserva o texto e mostra recuperação | teste de playback/retenção/filesystem + reload |
| AC-AAT-experience-01 | CAP-AAT-experience | Aplicação entregue preserva direção, hierarquia, proveniência, telas e interações binding do protótipo, exceto as quatro deviations registradas | comparação visual/interacional + normal-app smoke |
| AC-AAT-experience-02 | CAP-AAT-experience | Recording, transcribing, generating, saving, speaking, loading, vazio, erro, permissão negada, cancelamento e sucesso são distinguíveis por texto/forma, não só cor | automação de estados + inspeção visual |
| AC-AAT-experience-03 | CAP-AAT-experience | Fluxos Core são completos por teclado, têm foco previsível, labels/landmarks/status anunciáveis e contraste legível; nenhuma ação depende só de hover | auditoria de teclado/leitor/contraste + smoke |
| AC-AAT-experience-04 | CAP-AAT-experience | `prefers-reduced-motion` remove movimento não essencial; assets/fontes necessários ao shell e aos estados existem localmente e a UI não perde função sem CDN | teste reduced-motion e app offline |
| AC-AAT-experience-05 | CAP-AAT-experience | Layout amplo e estreito não produz overflow horizontal nem oculta ação Core; overlays recompõem sem bloquear campos/ações | inspeção em viewports do manifesto + resize da janela real |
| AC-AAT-experience-06 | CAP-AAT-experience | Os budgets p95 de overlay, transcrição e início de áudio são medidos no perfil de referência e atendidos antes da liberação; durante espera a UI permanece cancelável e responsiva | benchmark repetível + smoke de responsividade |
| AC-AAT-experience-07 | CAP-AAT-experience, CAP-AAT-capture, CAP-AAT-explain | Enquanto um quick flow está ativo, repetir seu atalho apenas traz o overlay para frente e acionar o outro mostra o job corrente com orientação para concluir/cancelar, sem criar job paralelo; ações Save/Copy & Save repetidas durante persistência produzem no máximo uma ideia e uma alteração de clipboard | testes de concorrência/idempotência + smoke com atalhos reais |

### Prototype interaction trace

| Prototype interaction | Acceptance coverage |
|---|---|
| `capture.open`, `capture.stop` | AC-AAT-capture-01; AC-AAT-capture-03 |
| `capture.cancel` | AC-AAT-capture-02 |
| `capture.processing-cancel`, `capture.retry` | AC-AAT-capture-05; AC-AAT-capture-06 |
| `capture.edit` | AC-AAT-capture-03 |
| `capture.copy`, `capture.save`, `capture.copy-save` | AC-AAT-capture-04 |
| approved deviation `capture.insert` | AC-AAT-capture-07; AC-AAT-capture-08 |
| `audio.retention` | Explicitly superseded by F6; AC-AAT-data-01 verifies discard-by-default plus per-item Keep |
| `audio.keep` | AC-AAT-data-01 |
| `explain.open` | AC-AAT-explain-01 |
| `explain.preview-consent` | AC-AAT-explain-02 |
| `explain.generate` | AC-AAT-explain-03; AC-AAT-explain-04 |
| `explain.cancel-retry` | AC-AAT-explain-05 |
| `explain.playback-toggle`, `explain.playback-stop` | AC-AAT-speak-01 |
| `explain.regenerate`, `explain.copy`, `explain.save` | AC-AAT-explain-04 |
| `idea.search-filter` | AC-AAT-organize-01 |
| `idea.open`, `idea.edit`, `idea.copy` | AC-AAT-library-02 |
| `idea.create-manual` | AC-AAT-library-01 |
| `idea.archive`, `idea.restore`, `idea.trash`, `idea.delete-permanent` | AC-AAT-library-03 |
| `collection.create`, `collection.rename`, `collection.archive-restore` | AC-AAT-organize-02 |
| `collection.filter` | AC-AAT-organize-01 |
| `tag.edit` | AC-AAT-organize-03 |
| `settings.hotkey-test` | AC-AAT-standalone-03 |
| `settings.microphone-test` | AC-AAT-providers-01; AC-AAT-capture-06 |
| `provider.test-manage` | AC-AAT-providers-01; AC-AAT-providers-03; AC-AAT-providers-04 |
| `settings.privacy` | AC-AAT-explain-02; AC-AAT-data-02 |
| `library.export` | AC-AAT-data-03; AC-AAT-data-04 |
| `demo.state-toggle` | AC-AAT-library-04; AC-AAT-experience-02 |
| `keyboard.navigation` | AC-AAT-experience-03 |
