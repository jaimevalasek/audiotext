---
slug: titlebar-integrada
status: done
lane: simple-plan
owner_agent: dev
created: 2026-09-02
---

# Simple Plan — Barra de título integrada ao aplicativo

## Objetivo

A janela deixa de ter a barra de título nativa do Windows: a `.titlebar` do
próprio aplicativo passa a ser a barra da janela — arrasta, dá duplo clique para
maximizar e traz minimizar / maximizar / fechar.

## Sintoma observado

Captura do dono (`colado-1788403090950.png`): uma faixa clara do Windows com
"AIOSON AudioText" e os três botões fica acima do cabeçalho escuro do aplicativo.
São duas barras empilhadas, uma delas fora do tema, e ~32 px de altura útil
perdidos.

## Diagnóstico

`tauri.conf.json` declara `"decorations": true` e `"theme": "Light"`, então o
Windows desenha a moldura clara enquanto o aplicativo renderiza escuro.

## Context selected

- `.aioson/skills/design/interface-design/SKILL.md` — modo conformidade: a
  `.titlebar` já existe com marca, ações rápidas e tokens; os botões de janela
  entram na mesma linguagem, sem direção visual nova.
- `src-tauri/src/desktop.rs:40-53` — `CloseRequested` é interceptado
  (`api.prevent_close()` + `window.hide()`): fechar recolhe para a bandeja, não
  encerra. O botão novo precisa passar pelo mesmo caminho.
- `src/lib/bridge.ts` — "a única porta entre React e Rust"; os controles de
  janela entram como um export ao lado de `bridge`, não como `invoke` solto.
- `src-tauri/capabilities/default.json` — superfície mínima explícita.

## Implementation intelligence

- **Padrão existente a seguir:** `HotkeyBadge` dentro de `AppShell.tsx` mostra
  que subcomponente privado do shell mora no próprio arquivo. `WindowControls`
  segue isso; não vira arquivo novo.
- **Alavanca antes de código próprio:** `data-tauri-drag-region` (arraste e
  duplo clique para maximizar já vêm do Tauri) e `getCurrentWindow()`. Nenhum
  comando Rust novo, nenhum estado novo no coordenador.
- **Fronteira de dados:** nenhuma. `close()` dispara `CloseRequested`, que o Rust
  já trata — o comportamento "fecha para a bandeja" é preservado por construção,
  em vez de reimplementado no React.
- **Estrutura:** `maximized` é estado da moldura, não do aplicativo; fica dentro
  de `WindowControls` e é reconciliado por `onResized`, porque Win+Seta e o
  arraste até o topo também maximizam.

## Escopo — paths esperados

| Path | Tipo |
|---|---|
| `src/components/AppShell.tsx` | behavior |
| `src/lib/bridge.ts` | behavior |
| `src/styles/app.css` | behavior |
| `src-tauri/tauri.conf.json` | support |
| `src-tauri/capabilities/default.json` | support |
| `src/components/AppShell.test.tsx` | support |
| `src/App.test.tsx` | support |

## Useful options considered

- **include now** — `decorations: false`; região de arraste no cabeçalho; três
  botões no canto direito; glifo de restaurar quando maximizada.
- **defer** — Snap Layouts do Windows 11 (o menu que aparece ao pairar sobre o
  botão maximizar). Botão desenhado pelo aplicativo não recebe esse menu sem
  interceptar `WM_NCHITTEST` no Rust; redimensionar pelas bordas, Win+Seta e o
  arraste até o topo continuam funcionando.
- **escalate** — nada.

## Done criteria

- Não há faixa do Windows acima do cabeçalho do aplicativo.
- Arrastar o espaço vazio do cabeçalho move a janela; duplo clique maximiza.
- Minimizar, maximizar/restaurar e fechar funcionam, e fechar recolhe para a
  bandeja exatamente como o botão nativo fazia.
- A janela ainda é redimensionável pelas bordas.

## Verification

```
npx vitest run src/components/AppShell.test.tsx src/App.test.tsx
npm run typecheck
npm run build:desktop   # e conferir a janela real
```

## Resultado

`done` em 2026-09-03. Verificado na janela real: sem faixa nativa, arraste no
espaço vazio do cabeçalho, glifo de restaurar correto quando maximizada.

**Efeito colateral medido e aceito.** Maximizada, a janela sem moldura mede
1936×1048 em -8,-8 numa área útil de 1920×1032 — comportamento padrão do
Windows para `WS_THICKFRAME` sem `WS_CAPTION`. São 8 px de fundo vazio fora da
tela em cada borda; nenhum controle fica inalcançável, porque o cursor é
limitado à tela e cai dentro do botão. Corrigir exige `WM_GETMINMAXINFO` ou
`WM_NCCALCSIZE` por subclasse de WndProc no Rust, e o projeto não tem nenhum
precedente de Win32 direto — fica parado até doer.

- `npx vitest run` — 160/160
- `npm run check:rust` — fmt e clippy `-D warnings` limpos, capabilities validadas
- `npm run build:desktop` — exit 0, 3m32s
- `npm run verify:bundle` — todos os checks passam
