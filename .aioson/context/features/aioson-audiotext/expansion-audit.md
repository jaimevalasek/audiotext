---
feature: aioson-audiotext
status: incorporated
updated_at: 2026-08-09
---

# Expansion Audit — AIOSON AudioText

## Inputs

- PRD: `.aioson/context/prd-aioson-audiotext.md`
- Prior expansion artifacts found: `.aioson/briefings/aioson-audiotext/expansion-scout.md` e `.aioson/context/features/aioson-audiotext/scope-expansion.md`
- Audit mode: prior-artifact

## Findings

| Severity | Finding | Evidence | Recommendation |
|---|---|---|---|
| high — resolved | Voz/clipboard podiam ser salvos sem regra para preencher o título obrigatório, abrindo espaço para título por LLM aplicado silenciosamente ou item inválido | O limite do PRD exige título de 1–200 caracteres, mas os overlays aprovados não pedem título | Criar título local determinístico e editável; manter sugestão LLM separada e opt-in |
| high — resolved | O áudio marcado Keep tinha persistência e exclusão, mas não uma forma de uso após salvo | O `expansion-scout.md`, o `scope-expansion.md` e o inventário do manifesto incluem reprodução do áudio retido | Expor playback da fonte original no detalhe e comportamento de falha/remoção observável |
| high — resolved | Trusted mode não dizia o que acontece quando o destino configurado muda | F4 autoriza confiança por provider, não consentimento reutilizável para qualquer endpoint/modelo futuro | Vincular consentimento ao destino efetivo e revogá-lo automaticamente quando provider, endpoint ou modelo mudar |
| high — resolved | Restore dizia “mesclar sem sobrescrever”, mas não distinguia duplicado idêntico de colisão divergente nem bloqueava paths hostis | Backup é parte da recuperabilidade Core e entra como input não confiável | Usar identidade estável, ignorar somente registro idêntico, relatar divergência sem overwrite e validar paths antes de mutar |
| medium — resolved | Global hotkeys, tray e Save permitiam interpretações incompatíveis sobre múltiplas instâncias e jobs concorrentes | O app é residente e os dois gestos podem ser repetidos enquanto um job assíncrono está ativo | Exigir instância única, um quick flow por vez e persistência idempotente |
| info | A expansão anterior usa `CAP-AAT-data-safety`, enquanto o PRD consolidou esse destino como `CAP-AAT-data` | `.aioson/context/features/aioson-audiotext/scope-expansion.md` é não canônico; o PRD possui uma única CAP atual de dados | Tratar `CAP-AAT-data` como destino canônico downstream; não criar capability paralela |

## Too Thin Check

- Missing Core/Recommended MVP items: nenhum após os patches acima.
- Missing user states/actions: nenhum bloqueante; playback do áudio Keep, colisão de restore e concorrência foram fechados no PRD.
- Missing acceptance criteria: nenhum bloqueante; cada correção foi convertida em AC observável.

## Operational Surface Audit

| Object | Expected surface | Missing action/state | Severity | Required PRD patch |
|---|---|---|---|---|
| Capture job | overlay de captura/resultado | repetição de atalho e concorrência com Explain | medium | `AC-AAT-experience-07` — aplicado |
| Audio asset | resultado + detalhe | reproduzir/parar o áudio Keep e recuperar falha de leitura/remoção | high | `AC-AAT-data-06` — aplicado |
| Idea | biblioteca + detalhe | título inicial quando o overlay não coleta título | high | MVP + `AC-AAT-library-01` — aplicado |
| Explanation job | overlay de compreensão | consentimento obsoleto após mudança de destino e resposta externa ativa/sem limite | high | Trust boundaries + `AC-AAT-explain-02/03/05` — aplicado |
| Collection | índice + seletor | destino das ideias quando a coleção é arquivada | medium | `AC-AAT-organize-02` — aplicado |
| Provider profile | Settings + tray | teste externo poderia reutilizar conteúdo do usuário e credencial do fallback não estava generalizada | medium | `AC-AAT-providers-01/02` — aplicado |
| Backup package | Settings + diálogo de restore | identidade de merge, colisão, path hostil e fronteira de Settings | high | fluxo 5 + `AC-AAT-data-03/04` — aplicado |

## Too Large Check

- V2 items pulled into MVP: nenhum.
- Optional items without approval: nenhum; export individual, múltiplas vozes, filtros salvos, glossário, board/workspace, busca semântica, sync e colaboração continuam fora ou opcionais.
- Classification/timeline risk: permanece `MEDIUM` pelas fronteiras nativas, modelos locais, provider externo, persistência e backup; os patches fecham ambiguidades sem adicionar um novo objeto de produto.

## PRD Patch Recommendations

- Add: correções listadas acima — incorporadas no mesmo PRD.
- Move to V2: nenhuma mudança; manter os deferrals existentes.
- Ask user: nenhuma decisão bloqueante.

## Sheldon Decision

Proceed. O PRD deixou de ser operacionalmente ambíguo nos pontos encontrados, preserva o recorte aprovado e não promove possibilidades de V2.
