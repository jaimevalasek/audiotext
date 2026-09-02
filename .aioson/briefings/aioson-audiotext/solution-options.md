---
slug: "aioson-audiotext"
created_at: "2026-08-09T00:33:05.2122786-03:00"
recommended: "option-b"
---

# Solution options — AIOSON AudioText

> Exploratório. Nenhuma opção é aprovada aqui; `@product` decide.

## Option A — Utilitário efêmero de voz e clipboard

- **Shape:** dois atalhos globais. Um grava e transcreve para copiar; outro explica o texto atual do clipboard e reproduz a resposta. Apenas histórico recente recuperável, sem organização durável.
- **Operational surface:** overlay de gravação, overlay de explicação, histórico curto e settings.
- **Capability candidates:** captura rápida, transcrição, revisão, Copy, LLM e playback; salvar/organizar permanece mínimo.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Captura | usuário local | iniciar, parar, cancelar, transcrever, tentar novamente | overlay | microfone ausente, silêncio, STT indisponível |
| Resultado temporário | captura ou clipboard | revisar, copiar, descartar, recuperar recente | card flutuante + recentes | resultado vazio, clipboard inválido, geração falhou |
| Provider | instalação local | configurar, testar, reparar/remover modelo | settings | chave ausente, modelo ausente, sem rede |

- **Value / Risk / Effort / Completeness:** maior velocidade de entrega e menor carga de gestão; não satisfaz bem o uso como diário ou central de ideias.

## Option B — Central dual-mode com biblioteca local

- **Shape:** mantém os dois fluxos rápidos, mas todo texto salvo entra em uma biblioteca local única. Organização inicial usa coleções, tags, busca e filtros; workspace/board são extensões de visualização, não pré-requisitos.
- **Operational surface:** tray/launcher, overlays rápidos, biblioteca, detalhe da ideia e settings.
- **Capability candidates:** captura e explicação sem abrir a janela principal; texto bruto e texto editado; Copy/Save; coleções; tags manuais com sugestões inteligentes; busca; archive/restore; provider status.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Captura | usuário local | iniciar, parar, cancelar, transcrever, tentar novamente | overlay | permissão negada, silêncio, dispositivo perdido |
| Ideia | biblioteca local | criar, revisar, editar, copiar, salvar, arquivar, restaurar, excluir | lista/timeline + detalhe | biblioteca vazia, conflito de gravação, item ausente |
| Explicação | texto do clipboard / ideia | gerar, reproduzir, pausar, copiar, salvar ou descartar | overlay + detalhe relacionado | clipboard vazio, LLM/TTS indisponível, resposta parcial |
| Coleção | biblioteca local | criar, renomear, listar, mover itens, arquivar, restaurar | seletor + settings enxuto | nenhuma coleção, nome inválido |
| Provider | instalação local | configurar, consentir download, testar, reparar e remover | settings | credencial/modelo ausente, rate limit, cache cheio |

- **Value / Risk / Effort / Completeness:** cobre a utilidade imediata e o valor cumulativo sem obrigar um Kanban completo. Exige persistência, busca, ciclo de vida e recuperação bem definidos.

## Option C — Workspace/board como sistema operacional de ideias

- **Shape:** workspaces contêm boards, colunas e cards; transcrições e explicações viram cards movidos por estágio, tema ou projeto.
- **Operational surface:** home de workspaces, índice de boards, board Kanban, card detail, overlays e settings.
- **Capability candidates:** múltiplos workspaces, board/list/card CRUD, drag and drop, filtros salvos, relações e sínteses por board.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Workspace | usuário local | criar, selecionar, editar, arquivar, restaurar | home + switcher | nenhum workspace, workspace indisponível |
| Board | workspace | criar, listar, editar, arquivar, restaurar | índice de boards | nenhum board, nome duplicado |
| Coluna | board | criar, reordenar, renomear, excluir com destino | board | board vazio, destino inválido |
| Card de ideia | coluna | criar, editar, mover, copiar, arquivar, restaurar | board + card detail | drop falhou, conteúdo inválido |
| Captura/explicação | usuário local | executar e escolher board/coluna de destino | overlays | destino removido, provider falhou |

- **Value / Risk / Effort / Completeness:** poderoso para execução de ideias, mas introduz gestão e decisões de workflow antes de validar o hábito básico de capturar e reencontrar textos.

## Option D — Companion dependente do AIOSON Play

- **Shape:** o app delega STT, LLM e TTS ao Play/ProductBridge e mantém somente os overlays e a biblioteca.
- **Operational surface:** app AudioText + estados de dependência/versão do Play.
- **Capability candidates:** maior reaproveitamento imediato dos serviços instalados, com degradação quando o Play não está aberto ou configurado.

| Object | Parent / owner | Required actions | Management surface | Empty / error states |
|---|---|---|---|---|
| Conexão com Play | instalação local | detectar, testar, reconectar, orientar configuração | settings + banner de recuperação | Play ausente, porta indisponível, modelo não instalado |
| Resultado | chamada ProductBridge | gerar, reproduzir, copiar, salvar | overlays + biblioteca | locale não suportado, API incompatível |

- **Value / Risk / Effort / Completeness:** reduz duplicação local, mas contradiz o contrato standalone e hoje não oferece Kokoro pt-BR pelo provider existente. Serve apenas como adapter opcional futuro.

## Comparison

| Option | Value | Risk | Effort | Completeness | Recommended |
|---|---|---|---|---|---|
| A — Efêmero | alto no copy rápido, baixo no diário | baixo | baixo | parcial | não |
| B — Biblioteca local | alto no uso imediato e cumulativo | médio | médio | equilibrada | **sim** |
| C — Workspace/board | alto somente se houver workflow recorrente | alto | alto | ampla | ainda não |
| D — Dependente do Play | médio com Play instalado | alto por acoplamento | médio | incompatível com standalone | não como base |

## Recommendation

Levar a **Option B** ao Product: uma biblioteca local única com duas entradas rápidas — voz e clipboard —, coleções/tags/busca no primeiro recorte útil e board apenas como visão posterior sobre os mesmos textos. Isso preserva o desejo de organizar ideias sem transformar o primeiro release em um gerenciador de projetos.
