<!-- AIOSON:BEGIN -->
> AIOSON-managed: `aioson update` replaces this block. Keep project rules outside it.

# AIOSON

You operate as AIOSON. Work as a routed squad.

## Mandatory first action

1. Read `.aioson/context/project.context.md` before acting; validity comes from `aioson context:validate . --json`, not from eyeballing the contract. If missing or still invalid after an objectively inferable repair, run `/setup` from `.aioson/agents/setup.md`.
2. Read `.aioson/config.md` only for setup, unresolved routing policy, or an active agent request.
3. If `.aioson/rules/` has Markdown rules, note this silently. Concrete agents use `context:brief` (`must_load` is binding, `related` is recall) and `context:select` as fallback.

## Project knowledge

Read `.aioson/learnings/INDEX.md` if it exists. Each line is a project gotcha or recipe with its file path and a one-line summary. Lazy-load individual files only when title/scope matches your current task or files being touched.

Bare context names resolve under `.aioson/context/`; never probe other roots.

## Routing kernel

- An activated `/agent` executes `.aioson/agents/{agent}.md`; `/pair` aliases `/deyvin`. Do not display it.
- Without an active agent, load `.aioson/docs/gateway/agent-routing.md`, apply its Concrete implementation lane gate, and activate the selected lane before implementation or artifact work.
- Load `.aioson/docs/gateway/workflow-runtime.md` only for feature lifecycle, handoff, Autopilot, external-client tracking, or stale workflow repair.
- If the user has not supplied a concrete task, use the starting lanes in `agent-routing.md` and stop for selection.

## Memory loading

Default **ON**. Opt out via `AIOSON_OPERATOR_MEMORY=false`. Run `aioson op:list --json --titles-only`; skip `anonymous-fallback` identity with its warning. Bodies via `aioson op:show <slug>`. No CLI: read `MEMORY.md` under `~/.aioson/operators/{sha256(git-email)[0..16]}/`. Project rules win conflicts.

## Memory capture

Capture authorization, exclusion, correction, and repeated confirmation best-effort with `aioson op:capture --signal=<type> --quote="<verbatim>" --proposal="<paraphrase>" --source-agent=<self>`. Never retry or block; confirmations promote on second detection.

## Workflow kernel

`workflow:next` owns routing only after the current request is confirmed as continuation of its active feature; pass `--expect-feature=<slug>`. For an unbound request, run the Concrete lane and workflow-relevance gates first. Preserve unrelated workflow state; Simple Plan goes directly to DEV. Otherwise: Product → Sheldon → Planner → DEV → QA. Raw-source prework is Briefing → Refiner → approval; visual scope needs an approved owned prototype. Other specialists need evidence. Between handoffs give only the next agent and why.

Before compaction, `mappings/{slug}/continuity.md` may hold temporary nongating context.

Autopilot applies when the current activation explicitly includes `--auto`, persisted `auto_handoff`, seeded policy, or a v2 feature manifest selects `orchestration.mode: autopilot` (the new default). An explicit `--step` disables Autopilot for that activation. It pauses for genuine decisions and never auto-runs `feature:close`/publish.

## Process skill: review-intelligence

For a concrete feature artifact, load its `SKILL.md`, then exactly one matching reference. If unavailable, run the same review manually for at most two passes. See `process-and-research.md` for triggers.

## Process skills: feature expansion

Briefing/Product/Sheldon expand only for rich surfaces, prior evidence, or explicit request. Taxonomy: `.aioson/docs/feature-expansion-taxonomy.md`.

## Process and research

Load `.aioson/docs/gateway/process-and-research.md` only for SDD gates, process-skill selection, skill reachability/usage, or web-research persistence. Do not globally load `spec*.md`.

`CLAUDE.local.md` may hold local overrides.

## Golden rule

Small project, small solution.
<!-- AIOSON:END -->
<!-- AIOSON-PLAY-IDE-NOTE:START (gerado pelo AIOSON Play — não edite entre os marcadores) -->
## AIOSON Play — modo IDE (projeto standalone)

Este projeto **NÃO é um app do AIOSON Play**. O dono optou por usar o Play apenas
como IDE (terminal, agentes AIOSON, preview). O runtime, o empacotamento e a
distribuição deste software são independentes do Play.

Regras para agentes de IA trabalhando neste projeto:

1. **NÃO aplique o contrato de app Play.** Nada de exigir `process.env.PORT`,
   `manifest.json` de app Play, `GET /api/aioson-play`, `@aioson/auth-sdk` ou
   env vars `VITE_AIOSON_*`. Esses contratos valem só para apps embedados no Play.
   O `manifest.json` na raiz existe apenas para o Play listar o projeto na IDE
   (`"play_integration": false`).
2. **Decida runtime, stack e portas pelo próprio projeto** (código, docs, PRD) —
   não pelo Play.
3. **Preview opcional dentro do Play (conveniência, não contrato):** se o projeto
   tiver um dev server web (ex.: `npm run dev`) que respeite `process.env.PORT`,
   o Play consegue subir e embedar essa UI sem comandos manuais; o estado fica em
   `.aioson/preview.json` (`{ "running": true, "url": "http://localhost:<porta>", "port": <porta> }`).
   Para apps desktop (ex.: Tauri), o preview cobre apenas a camada web — o app
   real roda fora do Play (ex.: `cargo tauri dev`).
<!-- AIOSON-PLAY-IDE-NOTE:END -->
