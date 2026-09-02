---
slug: tema-dark
status: in_progress
lane: simple-plan
owner_agent: dev
created: 2026-08-10
---

# Simple Plan — Tema dark

## Objetivo

Uma frase: o aplicativo passa a renderizar em tema escuro, com a escolha
Claro / Escuro / Sistema persistida junto das demais configurações.

## Context selected

- `.aioson/context/project.context.md` — desktop_app, Rust, pt-BR, MEDIUM.
- `.aioson/context/implementation-plan-aioson-audiotext.md` — "Storage: acesso somente
  pelo Rust"; F7 fixa a direção visual do protótipo como binding.
- `.aioson/briefings/aioson-audiotext/prototype.html` — contrato visual (claro).
- Repositório: `src/styles/tokens.css` já centraliza a paleta; `src/styles/app.css`
  ainda tem 29 cores literais fora dos tokens.

## Implementation intelligence

- **Padrão existente a seguir:** `AppSettings` em `src-tauri/src/state.rs` +
  comando `settings_update_hotkeys` + projeção via `app_snapshot`. O tema entra
  pelo mesmo caminho, não por um segundo armazenamento.
- **Alavanca antes de código próprio:** custom properties CSS já existentes.
  Nenhuma biblioteca de tema, nenhum context provider React, nenhum store global.
- **Fronteira de dados:** a preferência é persistida em `settings.json` pelo Rust;
  o React apenas resolve `system` via `matchMedia` e escreve `data-theme` no
  `<html>`. `localStorage` não é usado — não se cria um segundo store.
- **Estrutura:** a paleta escura fica em um único bloco `:root[data-theme='dark']`
  em `tokens.css`. As 29 cores literais de `app.css` viram tokens com os
  **mesmos valores no claro**, para o tema claro continuar byte-idêntico ao
  protótipo aprovado.

## Escopo — paths esperados

| Path | Tipo |
|---|---|
| `src/styles/tokens.css` | behavior |
| `src/styles/app.css` | behavior |
| `src/lib/theme.ts` | behavior |
| `src/App.tsx` | behavior |
| `src-tauri/src/state.rs` | behavior |
| `src-tauri/src/lib.rs` | behavior |
| `src/main.tsx` | support |
| `src/lib/types.ts` | support |
| `src/lib/bridge.ts` | support |
| `src/lib/theme.test.ts` | support |

Orçamento do lane: 5 behavior / 8 totais. Estimativa real: **6 behavior / 10
totais**. Motivo do excedente, não uma ampliação de escopo: o resultado
observável é único (o app em escuro), mas a persistência da preferência pertence
ao Rust por decisão de arquitetura já vigente, então a mesma fatia atravessa
`state.rs` + `lib.rs` e os três arquivos de suporte que só espelham o DTO. Nada
aqui adiciona jornada, regra de negócio ou integração.

## Useful options considered

- **include now** — `Claro | Escuro | Sistema` com `system` como padrão, resolvido
  por `matchMedia`; `color-scheme` no `:root` para scrollbar e controles nativos
  acompanharem; `--on-accent` para o texto sobre botão/toast manter contraste.
- **defer** — tema por janela (overlay de captura com tema próprio); transição
  animada na troca; alto contraste dedicado.
- **escalate** — `@product`: o padrão `system` faz o app abrir escuro num Windows
  escuro, o que desvia do default claro do protótipo aprovado (F7). É uma
  deviation visível e reversível pelo próprio controle; precisa constar no PRD
  antes do gate de fidelidade da Phase 5.

## Done criteria

1. `data-theme="dark"` no `<html>` repinta shell, biblioteca, detalhe, overlay de
   captura, modal e toast sem nenhuma cor clara remanescente.
2. Tema claro permanece idêntico ao atual (nenhum valor literal alterado).
3. A escolha sobrevive ao restart porque foi gravada em `settings.json`.
4. Texto sobre superfícies acentuadas mantém contraste legível nos dois temas.

## Verification — resultado

| Comando | Resultado |
|---|---|
| `npm run typecheck` | ✅ limpo |
| `npx vitest run` | ✅ **43/43** (eram 32; +8 em `theme.test.ts`, +3 no `App.test.tsx`) |
| `cargo fmt --all` | ✅ nenhuma alteração |
| `npm run test:rust` | ⛔ **recusado pelo coordenador** — RAM livre 3,64 GiB abaixo do piso de 5 GiB. Não contornado. |
| `npm run tauri:dev` | ⏳ smoke do dono |

O Rust ainda não foi compilado com estas mudanças. `Theme`, o campo `theme` em
`AppSettings` e o comando `settings_update_theme` estão escritos e formatados,
mas **sem prova de compilação**.

## Escopo adicional decidido durante a sessão

1. **Atalhos** (decisão do dono): o default de captura era `Ctrl+Shift+Space`, a
   mesma combinação que o AIOSON Capture registra para o launcher — colisão real,
   não hipotética. `src-tauri/src/assets/mod.rs` daquele projeto também toma
   `Ctrl+Shift+4` e `Ctrl+Shift+5`. Novo default: `Ctrl+Alt+G` (gravar) e
   `Ctrl+Alt+E` (explicar). Registrado no PRD e no plano; teste Rust
   `defaults_avoid_the_capture_app_accelerators` trava a regressão.
   Risco conhecido e aceito: em teclado ABNT2 o AltGr é Ctrl+Alt, então uma
   tecla mapeada em AltGr pode disparar o atalho. Nenhuma das duas letras tem
   mapeamento AltGr no ABNT2, e ambos continuam remapeáveis.
2. **Titlebar própria:** pedido do dono para *adicionar ao plano*, não implementar
   agora. Registrado como Phase 5b no plano de implementação e como deviation no
   PRD.

## Correção colateral

`vitest.setup.ts` definia `window.matchMedia` como `vi.fn()`, e o
`restoreMocks: true` do `vitest.config.ts` apagava a implementação depois do
primeiro teste — a partir do segundo, `matchMedia` devolvia `undefined`. Nenhum
teste tocava nisso antes, então o defeito estava invisível. Agora é uma função
simples, imune ao restore.

## Próximo passo

Liberar RAM (piso de 5 GiB) e rodar `npm run test:rust`. Depois o smoke:
`npm run tauri:dev` → Configurações → Aparência.
