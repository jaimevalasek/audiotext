---
feature: aioson-audiotext
status: incorporated
updated_at: 2026-08-09
---

# Scope Expansion — AIOSON AudioText

## Inputs

- PRD/briefing source: `.aioson/briefings/aioson-audiotext/briefings.md` aprovado.
- Prior expansion artifacts: `.aioson/briefings/aioson-audiotext/expansion-scout.md`; nenhum `scope-expansion.md` ou `expansion-audit.md` anterior.
- Visual authority: protótipo e manifesto aprovados, pertencentes a `aioson-audiotext`.
- User approval mode: recommended, com biblioteca local, coleções e tags confirmadas em F1; F2–F8 também vinculantes.

## Scope Buckets

| Bucket | Items | Why | Approval needed |
|---|---|---|---|
| Core | Desktop Windows 11 standalone; tray e dois atalhos; captura toggle; Whisper local; revisão/cópia; biblioteca local; explicação do clipboard; fala pt-BR; providers e privacidade explícitos | Fecha os dois jobs principais sem depender do Play | no |
| Recommended MVP | Texto manual; busca e filtros determinísticos; coleções; tags por item; sugestões opt-in; archive/lixeira/restore/delete; backup e restore; estados e acessibilidade do protótipo | Faz a central servir como memória pessoal recuperável, não apenas como transcritor | no — já decorre do briefing aprovado e da completude operacional |
| Optional V1 | Exportar uma ideia como arquivo; múltiplas vozes aprovadas; ordenações adicionais | Útil, mas Copy e backup já fecham o resultado principal | yes |
| Delight | Filtros salvos, ideias relacionadas, glossário editável e áudio temporário por prazo | Reduz trabalho repetido depois que houver uso real | yes |
| V2 / Later | Workspaces, board/Kanban, busca semântica, sync, colaboração, mobile e ports macOS/Linux | Exige novos objetos, permissões ou infraestrutura antes de validar o hábito | yes, future |
| Cut List | Monitoramento contínuo do clipboard, gravação sempre ativa, agentes autônomos, múltiplos providers por categoria, reuniões longas, diarização e editor de áudio | Aumenta risco, ambiguidade e superfície sem fechar o pedido inicial | no |

## Operational Surface Map

| Object | Parent / owner | Lifecycle states | Required actions | Management surface | Empty / error states | PRD destination |
|---|---|---|---|---|---|---|
| Capture job | usuário local | idle, recording, transcribing, ready, cancelled, failed | iniciar, parar, cancelar, retry, descartar, copiar e/ou salvar | overlay de captura e resultado | permissão negada, microfone ausente/perdido, silêncio, modelo ausente, timeout | CAP-AAT-capture |
| Audio asset | Capture job / Idea | in-memory, retained, discarded, deleted, failed | descartar após sucesso, Keep explícito, reproduzir quando mantido, excluir | resultado, detalhe da ideia e indicador de retenção | buffer perdido, falta de espaço, falha de limpeza | CAP-AAT-data-safety |
| Idea | biblioteca local | draft, saved, archived, trashed, restored, deleted | criar por voz/clipboard/manual, listar, abrir, editar, copiar, arquivar, restaurar, mover à lixeira, excluir | biblioteca, detalhe, arquivo e lixeira | biblioteca vazia, item ausente, persistência falhou | CAP-AAT-library |
| Explanation job | snapshot do clipboard / Idea | awaiting-consent, generating, ready, speaking, stopped, cancelled, failed | revisar quando exigido, consentir, gerar, retry, copiar, salvar, reproduzir e parar | overlay de compreensão | clipboard vazio/não textual/grande, credencial ausente, rate limit, timeout, TTS indisponível | CAP-AAT-explain; CAP-AAT-speak |
| Collection | biblioteca local | active, archived, restored | criar, listar, renomear, atribuir ideias, arquivar, restaurar | índice de coleções e seletor do detalhe | nenhuma coleção, nome duplicado/inválido | CAP-AAT-organize |
| Tag | Idea | applied, removed | criar ao digitar, aplicar, remover, pesquisar e receber sugestão corrigível | detalhe da ideia, linhas e filtros | nenhuma tag, sugestão incorreta | CAP-AAT-organize |
| Provider profile | instalação local | unconfigured, downloading, ready, degraded, failed, removed | configurar, consentir, testar, instalar, verificar, reparar, remover e revogar credencial/trusted mode | Settings e status no tray | chave/modelo ausente, checksum inválido, sem rede, cache/disco insuficiente | CAP-AAT-providers |
| Backup package | biblioteca local | generating, ready, invalid, restored, failed | exportar, escolher destino, inspecionar antes de restaurar e restaurar sem segredo/modelo | Settings + diálogo de restore | arquivo inválido, versão incompatível, conflito e espaço insuficiente | CAP-AAT-data-safety |

## Core Capability Closure

- Complete: todos os objetos Core possuem dono, ciclo de vida, ações, superfície de gestão e estados vazios/de erro destinados a CAPs do PRD.
- Missing / needs decision: nenhum item de escopo bloqueante; escolha de casca, variante Whisper e resultado do spike Kokoro pertencem ao planejamento/validação técnica, sob resultados observáveis já definidos pelo produto.
- Explicitly deferred: hard delete de coleção; rename/merge/delete global de tags; filtros salvos; retenção automática de áudio por prazo; workspace/board; sync e colaboração.

## Recommended Product Shape

- Include in PRD: central dual-mode local-first; biblioteca única; proveniência entre fonte, edição e derivado; coleções/tags manuais; sugestões reversíveis; ciclo de vida completo; backup restaurável; providers e falhas visíveis.
- Keep as optional: export individual e múltiplas vozes somente se não ampliarem risco nem atrasarem os dois jobs.
- Explicitly defer: board/workspace e qualquer automação que mova, oculte, arquive ou exclua ideias.

## Risks And Classification

- Scope risk: transformar a central em diário, leitor, Kanban e hub de providers ao mesmo tempo. O recorte mantém somente dois jobs rápidos e uma memória local.
- Delivery risk: áudio nativo, hotkeys, modelos locais, endpoint externo, keyring, persistência e backup atravessam várias fronteiras reais.
- Classification impact: o escopo deixa de ser MICRO; a amplitude de capacidades e fronteiras indica MEDIUM, sujeita ao classificador após CAP/AC completos.

## Cheap / Native Implementation Ideas

- O código do Play comprova padrões possíveis para Whisper local, áudio em memória, keyring e download verificado, mas é apenas evidência: o produto standalone não o reutiliza como dependência.
- O protótipo aprovado já fecha navegação, estados e interações; Planner deve preservar esse contrato e escolher o menor caminho técnico que o execute no aplicativo normal.
