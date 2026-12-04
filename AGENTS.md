<!-- AIOSON:BEGIN -->
Before anything else, read `.aioson/gateway/agents.kernel.md` and follow it: it holds this project's AIOSON instructions.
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
