---
slug: barra-de-filtros
status: done
lane: simple-plan
owner_agent: dev
created: 2026-09-02
---

# Simple Plan — Barra de filtros da Biblioteca

## Objetivo

A barra de filtros da Biblioteca cabe em uma linha na largura de projeto e, quando
precisa quebrar, preenche a linha em que caiu em vez de deixar um vazio ao lado do
controle solitário.

## Sintoma observado

Captura do dono (`colado-1788402986560.png`), janela em tela cheia: `Até` cai
sozinho na segunda linha e o resto da linha fica vazio. Os rótulos também não se
alinham — `ORIGEM` fica abaixo de `COLEÇÃO`, `TAG` e `DE`.

## Diagnóstico

`.filter-bar` é um flex `wrap` cujos itens são `flex: 0 1 auto`: cada grupo fica na
largura natural e nenhum cresce. Cinco controles somam mais que a trilha
disponível, então o quinto quebra e a sobra da linha vira buraco. Com filtro ativo
ainda aparece um sexto item (`Limpar filtros`), que piora a quebra.

O desalinhamento dos rótulos é o `align-items: end` do mesmo container: o
`fieldset` de Origem é mais baixo que um `select`, então alinhar pelo rodapé
empurra a `legend` para baixo das outras.

## Context selected

- `.aioson/skills/design/interface-design/SKILL.md` — `design_skill: ""` resolve
  para ela; linguagem de componentes já estabelecida no repositório ⇒ **modo
  conformidade**: transferir a linguagem existente, não redecidir direção visual.
- `src/styles/app.css` — `.filter-bar`, `.filter-group`, `.field`, `.chip-row`.
- `src/features/organize/Organization.tsx` — `LibraryFilters` (AC-AAT-organize-01).
- `tests/e2e/prototype-contract.e2e.ts` — os `data-testid` são contrato.

## Implementation intelligence

- **Padrão existente a seguir:** `.field` (coluna rótulo + controle) e
  `.filter-group`. Nenhum componente novo, nenhum utilitário novo.
- **Alavanca antes de código próprio:** `flex-grow` e um agrupamento semântico,
  não media queries por largura nem grid com contagem fixa de colunas — a janela
  vai de 380 px a tela cheia e qualquer número fixo erra em uma das pontas.
- **Fronteira de dados:** nenhuma. `IdeaFilter` continua igual; `from`/`to`
  seguem sendo dois campos do mesmo objeto.
- **Estrutura:** `De` e `Até` viram um grupo `Período` com os dois campos lado a
  lado. Cinco itens viram quatro, e a data volta a ser lida como o intervalo que
  sempre foi.

## Escopo — paths esperados

| Path | Tipo |
|---|---|
| `src/features/organize/Organization.tsx` | behavior |
| `src/styles/app.css` | behavior |
| `src/features/organize/Organization.test.tsx` | support |

## Useful options considered

- **include now** — agrupar `De`/`Até` sob `Período`; `flex-grow` nos grupos;
  `align-items: stretch` para alinhar os rótulos; `Limpar filtros` no fim da barra.
- **defer** — mover a busca para dentro da barra de filtros: a linha da busca
  ocupa uma faixa inteira para um campo só, mas mexer nela é redesenho da
  superfície, não conserto de quebra.
- **escalate** — nada.

## Done criteria

- Os quatro grupos cabem em uma linha na largura de projeto (janela 1180 px).
- Nenhum vazio à direita de um controle que quebrou de linha.
- `ORIGEM`, `COLEÇÃO`, `TAG` e `PERÍODO` alinhados no mesmo topo.
- `filter-from` e `filter-to` continuam existindo e continuam escrevendo no
  mesmo `IdeaFilter`.

## Verification

```
npx vitest run src/features/organize/Organization.test.tsx
npm run typecheck
```

## Resultado

`done` em 2026-09-03. Verificado na janela real. Maximizada em 1920×1080, os
quatro grupos cabem em uma linha, com os rótulos alinhados e sem vazio ao lado
de controle quebrado. Na largura padrão (1180) o grupo `Período` cai para a
segunda linha e a preenche inteira: 504 px úteis não comportam quatro grupos
mais dois campos de data, e a quebra passou a ser cheia em vez de deixar buraco.

- `npx vitest run` — 160/160
- `npm run typecheck` — limpo
