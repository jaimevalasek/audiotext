# AIOSON AudioText

Central pessoal de voz e texto para Windows 11. Você fala uma ideia, ela vira
texto editável, e você escolhe se apenas copia ou também guarda numa biblioteca
local. Um segundo gesto lê o texto atual do clipboard e devolve uma explicação
mais humana.

O aplicativo é **standalone**: não depende do AIOSON Play, não pede conta e não
usa nuvem. Rede só é acionada quando você configura um provider externo, com
destino e consentimento explícitos. O `manifest.json` na raiz existe apenas para
a IDE do Play listar o projeto (`play_integration: false`); nenhum contrato de
app Play é aplicado.

## Estado atual

| Fase | Escopo | Situação |
|---|---|---|
| 1 | Tray, atalhos, captura de voz até texto copiável ou salvo | em implementação |
| 2 | Clipboard até explicação segura | não iniciada |
| 3 | Biblioteca pesquisável, recuperável e exportável | não iniciada |
| 4 | Fala pt-BR e gestão de providers | não iniciada |
| 5 | Fidelidade, acessibilidade, budgets e instalador | não iniciada |

## Requisitos

- Windows 11 x64
- Rust 1.82+ (`rustc`, `cargo`)
- Node 20.19+ e npm
- WebView2 Runtime (já presente no Windows 11)

Para os testes end-to-end, dois binários externos:

```powershell
cargo install tauri-driver --locked
# Microsoft Edge WebDriver (msedgedriver) compatível com o WebView2 instalado
```

## Regra de build — leia antes do primeiro comando

**`scripts/build-windows.ps1` é o único entry point autorizado** para dev,
testes compilados, lint e bundle. Rust e Tauri conseguem esgotar a memória desta
máquina e derrubar o desktop junto. O coordenador:

- recusa iniciar abaixo de **5 GiB de RAM livre** ou **12 GiB de disco livre**;
- serializa compilações com um mutex — nunca duas ao mesmo tempo;
- usa 1 job de cargo abaixo de 8 GiB livres, no máximo 2 acima;
- fixa o heap do Node em 1536 MiB e roda em prioridade abaixo do normal;
- amostra a RAM a cada 2 s e, após três amostras abaixo de 2,5 GiB, encerra
  **apenas a própria árvore de processos**;
- promove o instalador para `artifacts/windows/<versão>` só depois de sucesso,
  preservando versões anteriores.

Os pisos são o controle. Não os reduza e não chame `cargo` ou `vite` direto para
"fazer passar" — se o build for recusado, feche aplicações e repita o comando.

```powershell
npm ci
npm run build:dry-run     # mostra as decisões de recurso sem compilar
npm run tauri:dev         # aplicativo real, com tray e atalhos
```

## Comandos

| Comando | O que faz |
|---|---|
| `npm run build:dry-run` | Avalia RAM/disco/jobs e imprime o comando, sem compilar |
| `npm run tauri:dev` | Sobe o aplicativo desktop real |
| `npm test` | Vitest sobre a camada React (não compila Rust) |
| `npm run typecheck` | `tsc --noEmit` |
| `npm run test:rust` | Testes Rust pelo coordenador |
| `npm run check:rust` | `cargo fmt --check` e `clippy -D warnings` |
| `npm run test:e2e:desktop` | WebdriverIO conduzindo o binário Windows |
| `npm run build:desktop` | Bundle NSIS per-user e promoção do artefato |
| `npm run verify:bundle` | Verifica PE, checksum, versão e assinatura do artefato |

Os scripts `*:inner` existem só para o processo filho já protegido pelo
coordenador. Não os invoque diretamente.

`npm run dev` sobe apenas o Vite. Serve para a preview embutida da IDE do Play e
respeita `process.env.PORT`. Ele **não** prova tray, atalhos, áudio, clipboard,
keyring nem instalador — nenhuma evidência de aceite sai dali.

## Onde ficam os seus dados

Tudo sob a pasta de dados do aplicativo do seu usuário (`%APPDATA%`), fora do
diretório de instalação, para que atualizar ou desinstalar não apague o que é
seu:

```
audiotext.sqlite     biblioteca local (WAL)
settings.json        atalhos e preferências
audio/               apenas o áudio que você marcou Keep
tmp-audio/           áudio temporário; limpo a cada inicialização
models/              transcritor e modelos baixados sob consentimento
```

Áudio de captura é **descartado por padrão**. Só o que você marcar como Keep no
resultado vira arquivo. Segredos ficam no Gerenciador de Credenciais do Windows,
nunca no banco, no backup ou nos logs.

## Transcritor local

O manifesto `src-tauri/resources/providers/whisper.json` fixa origem, versão,
tamanho, SHA-256 e licença de cada asset:

- `whisper-cli` do [whisper.cpp](https://github.com/ggml-org/whisper.cpp)
  v1.9.2 (build CPU x64, MIT);
- modelos `ggml-small-q5_1` e `ggml-large-v3-turbo-q5_0` de
  [ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp) (MIT).

O download só começa após consentimento explícito, transmite para um arquivo
`.part`, é verificado contra o checksum e só então é promovido. Um checksum que
não bate descarta o `.part` e preserva qualquer versão anterior já verificada.

A escolha entre as duas variantes ainda **não foi feita**: depende de um corpus
pt-BR gravado pelo owner (ver `tests/fixtures/stt/README.md`). Até lá o app usa a
menor variante como padrão, sem afirmar aprovação em nenhum gate.

## Estrutura

```
src/                  React 19 + TypeScript — envia intenções, renderiza projeções
  lib/bridge.ts       única porta para o Rust
  features/capture/   fluxo rápido de voz
src-tauri/src/        núcleo Rust — áudio, STT, storage, tray, atalhos
  quick_flow.rs       coordenador: um fluxo rápido por vez
  storage/            SQLite e ciclo de vida do áudio
scripts/              coordenador de build e verificação de bundle
tests/e2e/            WebdriverIO sobre o binário real
```

O frontend não recebe capability de filesystem, shell, clipboard ou segredo. Não
há plugin shell.

## Distribuição

Instalador NSIS per-user, identificador `com.aioson.audiotext`, sem
auto-updater. Atualizar é instalar a nova versão; os dados acima são preservados.
Assinatura Authenticode e canal de distribuição são requisitos externos: o
instalador local sem assinatura serve para QA e não autoriza publicação.
