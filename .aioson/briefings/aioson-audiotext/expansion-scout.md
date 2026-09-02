---
slug: "aioson-audiotext"
created_at: "2026-08-09T00:33:05.2122786-03:00"
status: "exploratory"
---

# Expansion Scout — AIOSON AudioText

## Why Scout

- Trigger: produto de uso repetido com áudio, transcrição, LLM, TTS, atalhos globais, biblioteca, filtros e hipótese de workspaces/boards.
- Prior expansion artifacts found: `../aioson-capture/.aioson/briefings/aioson-capture/expansion-scout.md`, usado apenas como referência de experiência rápida, estados visíveis e operação standalone.
- Limite observado: o produto deve continuar clean; expansão é mapa de decisão, não escopo aprovado.

## Possibility Map

| Lens | Useful possibilities | Why it matters | Risk |
|---|---|---|---|
| Captura imediata | atalho global, gravação toggle ou push-to-talk, review e Copy/Save | mantém a ideia no momento em que surge | estados invisíveis podem gravar ou descartar por engano |
| Memória pessoal | timeline, busca, coleções, tags, archive/restore | transforma transcrições isoladas em diário consultável | taxonomia manual demais reduz adoção |
| Organização inteligente | sugestão de título/tags, filtros por origem/tema/data e ideias relacionadas | reduz trabalho de catalogação | LLM pode classificar errado e criar falsa organização |
| Compreensão por clipboard | explicar texto, mostrar resposta, copiar/salvar e ouvir | cria uma segunda utilidade forte sem exigir troca de app | conteúdo sensível pode ser enviado a provider externo |
| Voz local | STT local e TTS pt-BR com modelos baixados sob consentimento | privacidade e uso offline | download, RAM, latência, G2P e qualidade variam por hardware |
| Visões evolutivas | lista, timeline e depois board como visões da mesma biblioteca | permite crescer sem duplicar dados | board pode antecipar workflow e CRUD sem valor validado |

## Operational Surface Map

| Object | Parent / owner | Lifecycle states | Required actions | Management surface | Empty / error states | Bucket |
|---|---|---|---|---|---|---|
| Capture job | usuário local | idle, recording, stopping, transcribing, ready, cancelled, failed | iniciar, parar, cancelar, retry, abrir resultado | overlay flutuante | microfone ausente, permissão negada, silêncio, dispositivo perdido, timeout | Core |
| Audio asset | Capture job | in_memory, retained, expired, deleted, failed | descartar, manter quando permitido, reproduzir, excluir | resultado + settings de retenção | buffer corrompido, espaço insuficiente, exclusão falhou | Core, com retenção ainda não decidida |
| Idea | biblioteca local | draft, saved, archived, restored, deleted | revisar, editar, titular, copiar, salvar, arquivar, restaurar, excluir | timeline/lista + detalhe | biblioteca vazia, gravação falhou, item não encontrado | Core |
| Explanation job | clipboard text ou Idea | loaded, awaiting_consent, generating, ready, speaking, stopped, failed | confirmar, cancelar, retry, play/pause/stop, copiar, salvar | overlay de compreensão | clipboard vazio/não textual, provider sem chave, rate limit, TTS indisponível | Core |
| Collection | biblioteca local | active, archived, restored, deleted | criar, listar, renomear, mover ideias, arquivar, restaurar | seletor + painel de coleções | nenhuma coleção, nome inválido, coleção em uso | Recommended MVP |
| Tag | biblioteca local | active, renamed, merged, deleted | criar, aplicar/remover, renomear, mesclar, excluir | chips + gestor enxuto | nenhuma tag, sugestão incorreta | Recommended MVP |
| Saved filter | biblioteca local | active, edited, deleted | criar, aplicar, editar, excluir | barra de filtros | nenhum resultado, regra inválida | Optional V1 |
| Board view | biblioteca ou coleção | active, configured, archived | criar visão, configurar colunas, mover ideias, remover visão | board | nenhuma coluna, regra de estágio ausente | V2 / Later |
| Provider profile | instalação local | unconfigured, ready, downloading, busy, degraded, failed | configurar, consentir, testar, reparar, remover modelo/credencial | settings | chave/modelo ausente, checksum inválido, sem rede, cache cheio | Core |

## Missing Management Surfaces

- Primeiro uso que configure microfone, atalhos e providers sem onboarding longo.
- Indicador inequívoco de gravação, transcrição, geração e playback, sempre com Cancel/Stop.
- Política do áudio original: descarte após transcrição, retenção opt-in ou retenção por prazo.
- Gestão de itens arquivados, lixeira/restore e export/backup da biblioteca.
- Tratamento de conflito de atalhos; `Ctrl+Shift+C` conflita com Copy em terminais comuns.
- Consentimento antes de enviar clipboard ou transcrição a um provider externo e indicação do destino.
- Instalação, verificação, reparo, remoção e uso de disco dos modelos locais.
- Distinção entre transcrição bruta, texto corrigido pelo usuário e texto transformado por LLM.
- Recuperação após crash durante captura, persistência ou geração.

## Likely MVP Shape

- **Core:** aplicativo desktop standalone em Rust; tray; dois atalhos configuráveis; captura de voz até texto editável; Copy/Save; biblioteca local com detalhe, archive/restore/delete; fluxo clipboard → explicação textual; playback por um provider TTS aprovado; settings e falhas acionáveis.
- **Recommended MVP:** busca textual; coleções; tags manuais com sugestões opt-in; filtros por origem/data/tag/coleção; export individual e backup recuperável; STT local instalável ou um único provider remoto bem delimitado.
- **Optional V1:** filtros salvos, manter áudio por item, resumo/título automático, adapter opcional para serviços do Play quando presentes.
- **Not enough evidence yet:** board/workspace como objeto real; envio automático sem confirmação; provider LLM inicial; motor e modelo STT; implementação Kokoro pt-BR; tempo máximo de gravação; orçamento de latência/RAM/disco; suporte inicial além de Windows.

## Discussion Questions

- [decision-required] O primeiro release usa biblioteca + coleções, deixando workspace/board como visão posterior?
- [decision-required] O áudio original é descartado após transcrição bem-sucedida por padrão, com Keep explícito?
- [decision-required] O atalho de clipboard sempre pede confirmação antes de enviar texto a uma LLM externa ou pode haver um modo confiável de envio imediato?
- [decision-required] Qual provider LLM inaugura o V1 e como o usuário fornece a credencial?
- [research-able] Qual combinação Tauri/Rust + captura de áudio + whisper.cpp entrega melhor latência e empacotamento no Windows 11?
- [research-able] Kokoro-82M com vozes pt-BR e o G2P disponível produz qualidade suficiente no runtime Rust escolhido?
- [testable] Qual tempo entre Stop e texto editável, e entre Explain e início da fala, mantém a ferramenta no fluxo?

## Do Not Pull Into MVP Yet

- Colaboração, times, permissões multiusuário e comentários.
- Sincronização em nuvem, conta obrigatória ou aplicativo móvel.
- Kanban completo com workspaces/boards/colunas como modelo primário.
- Monitoramento contínuo do clipboard ou gravação sempre ativa.
- Agentes autônomos que executam instruções encontradas no texto copiado.
- Busca semântica, embeddings, clusterização automática e sínteses periódicas.
- Transcrição de reuniões longas, diarização e importação de mídia extensa.
- Editor de áudio, clonagem de voz ou múltiplos providers por categoria no primeiro release.

## Recommendation

Proceed to product definition? **Sim, com a Option B como recomendação e as decisões de privacidade/provider explícitas no PRD.** O corte parece pelo menos `SMALL`; incorporar board completo, múltiplos providers locais/remotos e sync no V1 pode elevar o risco e a classificação para `MEDIUM`.
