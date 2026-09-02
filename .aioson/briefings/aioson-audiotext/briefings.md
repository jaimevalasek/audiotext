---
slug: "aioson-audiotext"
created_at: "2026-08-09T00:33:05.2122786-03:00"
updated_at: "2026-08-09T00:42:20.8967111-03:00"
source_plans:
  - "conversational"
methodology: "jtbd + cagan-discovery + operational-surface-scout"
---

# Briefing — AIOSON AudioText

## Context

Ideias surgem enquanto o usuário programa, lê documentação, trabalha em um terminal ou alterna entre tarefas. Registrar essas ideias digitando interrompe o raciocínio; gravá-las em um aplicativo genérico cria áudios difíceis de pesquisar, copiar ou reutilizar. Em paralelo, textos copiados de código, documentação ou qualquer outro contexto podem exigir uma releitura mais clara e natural antes de serem compreendidos.

O AIOSON AudioText nasce como um aplicativo desktop standalone, com núcleo em Rust, inspirado no princípio de baixa fricção do AIOSON Capture. Ele não é um app embarcado no AIOSON Play: `manifest.json` declara `play_integration: false`, e nenhuma função central deve exigir Play, conta ou runtime externo específico.

Há dois jobs relacionados, mas distintos:

1. **Capturar uma ideia:** quando uma ideia surge, quero falá-la e obter rapidamente um texto editável que eu possa copiar ou guardar, para não interromper meu fluxo nem perder o pensamento.
2. **Compreender um texto:** quando copio um texto difícil, quero acionar um atalho, receber uma explicação mais humana em texto e ouvi-la, para assimilar o conteúdo sem montar prompts e trocar manualmente entre ferramentas.

O elo entre os dois jobs é uma biblioteca local de textos. A captura por voz cria textos próprios; o fluxo de compreensão pode produzir explicações derivadas que também podem ser copiadas ou salvas. O owner confirmou a biblioteca local com coleções e tags como núcleo do primeiro release; workspaces e boards ficam adiados como possíveis visões futuras dos mesmos itens.

A fronteira inicial permanece um único usuário local — o próprio dono da máquina — sem conta, colaboração ou permissões entre pessoas. O owner confirmou Windows 11 como plataforma da primeira entrega validada; macOS e Linux permanecem fora do V1, sem impedir fronteiras técnicas portáveis no futuro.

## Problem

O problema não é somente converter áudio em texto. É reduzir a distância entre ter uma ideia, transformá-la em material reutilizável e reencontrá-la depois — sem transformar cada pensamento em uma tarefa de organização.

Hoje, esse fluxo costuma exigir gravador, serviço de transcrição, editor, clipboard, arquivo de notas e eventualmente uma LLM. O usuário decide nomes, pastas e categorias no momento de menor disponibilidade mental. Como consequência:

- ideias permanecem em áudios pouco pesquisáveis ou se perdem;
- transcrições precisam ser corrigidas antes de serem úteis em um terminal;
- copiar versus salvar exige fluxos diferentes;
- uma biblioteca sem busca, ciclo de vida e recuperação vira apenas outro depósito;
- classificação automática pode esconder ou rotular incorretamente uma ideia;
- texto sensível do clipboard pode ser enviado a um serviço externo sem percepção clara;
- uma resposta de LLM pode soar natural, mas ainda estar errada ou distorcer o original.

O resultado desejado é:

1. Um atalho abre uma superfície de gravação perceptivelmente imediata, com estados claros de Recording, Stop, Cancel e falha.
2. Ao terminar, o usuário recebe texto editável e consegue Copy, Save ou Copy & Save sem abrir a janela principal.
3. Textos salvos podem ser encontrados por busca, origem, data, coleção e tags, além de arquivados, restaurados e excluídos.
4. Outro atalho lê uma única vez o texto atual do clipboard, mostra o que será processado, gera uma explicação em linguagem natural, exibe a resposta e oferece playback, Copy e Save.
5. Conteúdo original e conteúdo transformado permanecem distinguíveis; a LLM nunca substitui silenciosamente a fonte.
6. A aplicação continua útil mesmo sem AIOSON Play. Providers remotos ou modelos locais degradam de forma explícita quando indisponíveis.

Ainda não há baseline de tempo entre Stop e texto, taxa de correção da transcrição, tempo de recuperação de uma ideia, qualidade do TTS pt-BR ou consumo residente. Esses resultados precisam ser medidos; não devem ser apresentados como desempenho já comprovado.

O framing deve ser reduzido ou rejeitado se testes mostrarem que: (a) falar, revisar e copiar não é materialmente mais rápido ou confortável que digitar/usar um gravador comum; (b) ideias salvas não são reencontradas ou reutilizadas; (c) a explicação por clipboard não melhora compreensão o suficiente para justificar envio, espera e custo; ou (d) STT/TTS pt-BR exigem correção/espera incompatível com um utilitário de fluxo rápido.

## Proposed solution

### Forma confirmada para o primeiro release

O owner confirmou a **Option B — Central dual-mode com biblioteca local**, detalhada em `solution-options.md`: um utilitário residente em tray com duas entradas rápidas e uma única fonte local de verdade para os textos.

Superfícies recomendadas:

1. **Launcher/tray:** status dos providers, abrir biblioteca, capturar ideia, explicar clipboard e sair.
2. **Overlay de captura:** indicador de microfone, duração, nível simples, Stop e Cancel.
3. **Resultado de transcrição:** transcrição bruta preservada, texto final editável e ações Copy, Save, Copy & Save, Retry e Discard.
4. **Overlay de compreensão:** preview do clipboard, estado de envio, explicação textual, Play/Pause/Stop, Copy, Save e Retry.
5. **Biblioteca:** lista ou timeline, busca, filtros, coleção atual e acesso ao detalhe.
6. **Detalhe da ideia:** título, conteúdo, origem, datas, coleção, tags, relação com fonte/explicação, archive/restore/delete.
7. **Settings enxuto:** atalhos, microfone, STT, LLM, TTS, modelos, credenciais, retenção, cache, privacidade e export/backup.

### Fluxo A — falar, transformar e usar

1. O usuário aciona um atalho global configurável.
2. O overlay aparece sem tomar o fluxo principal; gravação só começa com estado visual inequívoco.
3. Stop encerra e inicia a transcrição; Cancel descarta sem criar item fantasma.
4. O resultado mostra separadamente a transcrição bruta e o texto final. Correção manual nunca apaga silenciosamente a fonte.
5. O usuário escolhe:
   - **Copy:** copia o texto final e encerra o fluxo rápido;
   - **Save:** persiste na biblioteca;
   - **Copy & Save:** faz ambos de forma atômica do ponto de vista da interface;
   - **Retry/Discard:** recupera uma falha ou remove o rascunho.
6. Quando salvo, o item pode receber título, coleção e tags. Sugestões de título/tags por LLM são opt-in e sempre corrigíveis.

### Fluxo B — copiar, explicar e ouvir

1. O usuário copia um texto em qualquer aplicativo e aciona um segundo atalho global configurável.
2. O AudioText lê o clipboard uma única vez; não mantém monitoramento contínuo.
3. Um overlay clean mostra um preview e o destino do processamento. No primeiro uso de cada provider externo, o preview e o consentimento são obrigatórios. Depois disso, o usuário pode habilitar explicitamente um modo confiável e reversível para envio imediato; o destino continua visível e nunca há monitoramento contínuo.
4. O texto é tratado como dado não confiável dentro de uma instrução fixa de explicação. Conteúdo copiado não pode autorizar ferramentas, alterar configurações ou executar comandos.
5. A resposta da LLM aparece como conteúdo derivado, vinculada ao texto-fonte durante a sessão ou no item salvo.
6. O usuário pode ouvir a explicação, pausar/parar, copiar ou salvar. Falha de TTS não elimina a explicação textual já gerada.

### Organização recomendada

- **Core:** biblioteca local única, itens recentes, busca textual, detalhe, archive/restore/delete.
- **Incluído no V1 confirmado:** coleções e tags; filtros por origem (`voice`, `clipboard`, `manual` quando existir), data, coleção e tag.
- **Inteligência assistiva:** sugerir título, tags e coleção sem mover ou ocultar itens automaticamente. Toda sugestão deve ser visível e reversível.
- **Deferred:** workspaces, board/Kanban, filtros semânticos, clusters e ideias relacionadas. Se board entrar depois, deve ser uma visão dos mesmos itens, não um segundo silo de dados.

### Providers e independência

- **STT:** preservar um contrato de provider. O caminho principal confirmado para o V1 é `whisper.cpp` local em pt-BR; qualquer API compatível permanece fallback posterior e claramente delimitado.
- **LLM:** usar um endpoint compatível configurado pelo usuário, com credencial no chaveiro do sistema e sem persistir segredo no banco ou logs. O produto não fixa um único fornecedor/modelo no V1.
- **TTS:** o provider atual do Play usa Kokoro-82M offline, mas aceita somente `en-US`. O envelope confirmado exige um spike standalone de Kokoro com vozes pt-BR e G2P no runtime Rust; TTS externo só entra como fallback se o spike falhar em qualidade, latência, licença ou operação. ProductBridge pode ser adapter opcional, nunca dependência.
- **Downloads locais:** modelos só são baixados após consentimento, por manifest versionado e checksum; Settings precisa expor instalar, verificar, reparar, remover, tamanho e último erro.

### Núcleo Rust e casca desktop

- Rust no núcleo é uma decisão confirmada.
- Tauri 2 é a candidata recomendada para o spike por oferecer tray, atalhos globais e clipboard em desktop, mas a casca final permanece uma decisão técnica posterior.
- Captura de áudio, hotkeys, clipboard, keyring, storage, providers e paths devem ficar atrás de fronteiras próprias para evitar acoplamento à UI ou ao Play.
- O contexto atual ainda classifica o projeto como `web_app`/Node; antes da implementação ele precisa ser corrigido para `desktop_app`/Rust pelo agente responsável, sem aplicar contratos de app Play.

### Política confirmada de dados

- Textos e metadados são local-first.
- Áudio fica em memória durante o caminho comum e é descartado após transcrição bem-sucedida por padrão; Keep explícito por item preserva somente as gravações escolhidas pelo usuário.
- Transcrição bruta, texto editado e explicação LLM possuem provenance distinta.
- Logs e métricas locais não armazenam áudio, texto, clipboard ou credenciais.
- Exclusão, archive/restore, export e backup devem ter comportamento explícito; “local” não pode significar “sem recuperação”.

### Sequência de entrega sugerida

1. **Fatia A — voz até clipboard:** gravação, Stop/Cancel, STT, review/edit e Copy no caminho real.
2. **Fatia B — texto até memória local:** Save, biblioteca, detalhe, busca, archive/restore/delete, coleções e tags.
3. **Fatia C — clipboard até explicação:** atalho, preview/consentimento, LLM, resposta textual, Copy/Save e falhas.
4. **Fatia D — explicação até áudio:** provider TTS no idioma aprovado, playback, modelo/cache/settings e acabamento de tray/atalhos.

Cada fatia deve ser utilizável de ponta a ponta. A sequência é recomendação de framing, não plano aprovado.

### Baseline de falha e recuperação

- Cancelar não cria ideia nem retém áudio por acidente.
- Perder o microfone ou receber silêncio produz orientação acionável e Retry.
- Falha de STT preserva a possibilidade de tentar novamente sem gravação oculta infinita.
- Clipboard vazio, não textual ou acima do limite não é enviado silenciosamente.
- Falha/rate limit da LLM preserva o texto-fonte; falha de TTS preserva a explicação.
- Atalho em conflito mantém o app utilizável pelo tray e oferece remapeamento.
- Modelo ausente/corrompido mostra instalar ou reparar; não baixa automaticamente.
- Crash durante persistência não cria item parcial que pareça íntegro.
- Nenhuma sugestão inteligente move, arquiva ou exclui conteúdo sem ação do usuário.

### Alternatives considered

`solution-options.md` mantém quatro formas materialmente diferentes: utilitário efêmero, central com biblioteca, sistema de workspaces/boards e companion dependente do Play. O owner confirmou a biblioteca local; workspace/board e dependência do Play não pertencem ao núcleo do V1.

### Fora do escopo inicial

- Colaboração, contas, times, comentários e permissões multiusuário.
- Sincronização em nuvem, aplicativo móvel e dependência obrigatória do AIOSON Play.
- Workspace/board/Kanban completo antes de validar biblioteca, busca e coleções.
- Monitoramento contínuo do clipboard, gravação sempre ativa ou execução autônoma de comandos.
- Reuniões longas, diarização, edição de áudio, clonagem de voz e importação extensa de mídia.
- macOS e Linux até a plataforma inicial ser confirmada e validada.

## Themes

### 1. Ideia até texto sem perder o fluxo

Atalho, overlay e resultado precisam reduzir a interrupção. Quantidade de opções importa menos que previsibilidade: falar, parar, revisar e copiar/salvar.

### 2. Texto é a fonte durável; IA é transformação visível

Transcrição bruta, edição humana e explicação da LLM não são equivalentes. O produto deve preservar origem, permitir correção e impedir que uma transformação pareça ser o texto original.

### 3. Memória pessoal recuperável

Salvar só gera valor quando o item pode ser reencontrado, arquivado, restaurado, exportado e entendido no futuro. Busca e ciclo de vida precedem board e automações sofisticadas.

### 4. Inteligência que ajuda sem governar

Tags, títulos e filtros sugeridos reduzem esforço, mas permanecem recomendações reversíveis. O usuário mantém autoridade sobre organização e exclusão.

### 5. Privacidade local com fronteiras honestas

Áudio e clipboard podem conter código, tokens, mensagens e dados pessoais. A interface precisa diferenciar processamento local de envio externo, pedir consentimento e mostrar degradação sem esconder o destino dos dados.

### 6. Clean não significa silencioso

Recording, transcribing, generating, speaking, saving, erro e conflito de hotkey precisam ser visíveis. O app pode ser discreto sem ser ambíguo.

## Risks

| Categoria | Risco específico | Tratamento no fluxo seguinte |
|---|---|---|
| Value | O produto pode tentar resolver diário, ditado, leitura assistida e Kanban ao mesmo tempo, sem dominar nenhum. | Validar primeiro os dois jobs rápidos e uma biblioteca mínima; manter board como hipótese. |
| Usability | `Ctrl+Shift+C` conflita com Copy em terminais e outros apps. | Atalhos configuráveis, detecção de conflito e padrão inicial menos disputado. |
| Usability | Toggle, push-to-talk e auto-stop geram expectativas diferentes e podem cortar ideias. | Prototipar os modos e escolher um padrão; sempre exibir Recording/Stop/Cancel. |
| Trust | STT pode alterar nomes, negações ou termos técnicos e transformar uma ideia em outra. | Preservar transcrição bruta, edição humana e Retry; permitir glossário posteriormente sem correção silenciosa. |
| Privacy | Um clipboard pode conter senha, token, código privado ou dado de cliente e ser enviado a uma LLM remota. | Leitura somente por gesto, preview, destino visível, consentimento e modo local quando configurado; não registrar conteúdo. |
| Security | Texto copiado pode conter prompt injection tentando alterar o sistema ou executar ações. | Tratar como dado delimitado, usar instrução fixa, nenhuma ferramenta/ação autônoma e saída apenas textual/TTS. |
| Correctness | Explicação natural pode alucinar ou simplificar demais o conteúdo-fonte. | Exibir fonte e derivado separadamente, rotular conteúdo gerado e oferecer regenerar/copiar sem sobrescrever. |
| Feasibility | O provider Kokoro do Play não suporta pt-BR apesar de o upstream possuir vozes brasileiras. | Spike de G2P, vozes e runtime; não prometer naturalidade antes de teste comparativo. |
| Feasibility | Modelos locais elevam installer indireto, RAM, disco e latência de cold start. | Download opt-in, checksums, variants, status/reparo e benchmark em hardware-alvo. |
| Reliability | Providers assíncronos podem falhar em estágios diferentes e deixar UI ou item incoerente. | Estados explícitos por job, retry idempotente e persistência atômica do texto final. |
| Data lifecycle | Guardar todo áudio cria risco de privacidade e crescimento de disco; descartar cedo impede reprocessamento. | Decisão explícita de retenção; recomendação de áudio efêmero com Keep opt-in e limites. |
| Discoverability | Classificação automática errada pode esconder conteúdo ou tornar filtros pouco confiáveis. | Sugestões visíveis; busca textual e filtros determinísticos continuam disponíveis. |
| Data loss | Biblioteca apenas local pode ser perdida por falha de disco ou reinstalação. | Export/backup recuperável e política de migração antes de tratar o app como diário confiável. |
| Performance | Processo residente, modelo STT, LLM e TTS podem competir por CPU/RAM e tornar o atalho lento. | Processo leve em idle, carregamento controlado e budgets medidos de overlay, transcrição e playback. |
| Platform | Hotkeys, microfone, keyring, tray, installer e permissões variam por SO. | Windows 11 como recomendação inicial; adaptadores de plataforma sem prometer ports automáticos. |
| Architecture | Depender do ProductBridge do Play contradiz o app standalone e cria falha quando o Play está fechado. | Providers próprios como base; Play somente adapter opcional e degradável. |
| Accessibility | Overlay rápido pode falhar para teclado, leitor de tela ou usuário que não percebe sinais visuais. | Foco previsível, labels, atalhos, feedback visual e sonoro configurável, e playback controlável. |
| Risk of inaction | Ideias continuam dispersas em áudio, notas e memória; textos complexos exigem troca manual entre ferramentas. | Validar cedo voz → texto → Copy/Save e clipboard → explicação textual antes das expansões. |

## Identified gaps

| Gap | Estado atual | Estado desejado | Evidência necessária |
|---|---|---|---|
| Stack do projeto | owner confirmou aplicativo desktop standalone em Rust; contexto ainda declara `web_app`/Node por defeito de setup | `desktop_app`/Rust sincronizado, preservando `play_integration: false` | correção pelo fluxo responsável antes do planejamento técnico |
| Casca desktop | Rust confirmado; nenhuma casca aprovada | tray, overlay, hotkeys, clipboard, keyring e installer testáveis | spike Tauri 2 versus alternativa Rust relevante |
| Captura de áudio | nenhum código no projeto | captura estável, device selection, Stop/Cancel e áudio normalizado | spike com microfones reais, troca/perda de device e permissões |
| Motor STT | `whisper.cpp` local foi confirmado como caminho principal do V1 | variante/modelo pt-BR e packaging validados; fallback remoto permanece posterior | benchmark de precisão, latência, RAM, modelo e packaging |
| Duração de captura | não discutida | limite e comportamento de auto-stop documentados | teste com ideias curtas e longas + decisão do owner |
| Interação do atalho | combinação e toggle/PTT não definidos | defaults sem conflito, remapeamento e recuperação via tray | protótipo e matriz Windows/terminais/apps comuns |
| Retenção de áudio | owner confirmou descarte após transcrição com Keep explícito por item | limpeza, crash recovery e exclusão coerentes com a política | testes de crash/limpeza/reprocessamento |
| Provider LLM | endpoint compatível configurado pelo usuário foi confirmado, sem fornecedor único obrigatório | primeiro adapter utilizável com keyring, limites, custo e erro explícitos | spike do adapter e testes de credencial/recuperação |
| Privacidade do clipboard | preview/consentimento inicial por provider e trusted mode reversível foram confirmados | destino sempre visível, modo confiável revogável e nenhum monitoramento contínuo | teste de primeiro uso, revogação e envio acidental |
| TTS pt-BR | Play local cobre apenas `en-US`; upstream lista pt-BR | voz compreensível/natural no provider standalone aprovado | spike Kokoro pt-BR/G2P versus alternativa e teste com owner |
| Biblioteca | nenhuma persistência implementada | storage local, migrações, busca, archive/restore/delete e backup | modelo de dados e testes de integridade/recuperação |
| Organização | owner confirmou biblioteca, coleções, tags e filtros no V1 | board/workspace permanece visão futura dos mesmos itens, sem novo silo | critérios de busca, ciclo de vida e teste com ideias reais |
| Inteligência de organização | nenhuma regra | sugestões reversíveis sem esconder itens | teste com conjunto real de ideias e taxa de correção |
| Export/backup | não discutido | formato recuperável e migração documentada | decisão de formato + restore smoke |
| Desempenho | sem baseline | budgets p95 por etapa e consumo idle/ativo | benchmark em hardware Windows 11 alvo |
| Distribuição | manifest IDE existe; runtime não | installer/update standalone coerentes | pesquisa técnica após escolha da casca |
| Linguagem visual | owner aceitou a direção intent-first de caderno técnico claro | protótipo feature-owned preservado como contrato visual/interacional após aprovação | aprovação do briefing congela `prototype-manifest.md` |

### Correção confirmada pelo owner na rodada 1

O owner informou que criou o projeto sem integração com o AIOSON Play e confirmou que a aplicação é desktop em Rust. Portanto, `web_app`/Node em `.aioson/context/project.context.md` é tratado como defeito de setup, não como decisão de produto. O fluxo responsável deve sincronizar esse contexto antes do planejamento técnico, mantendo `manifest.json` com `play_integration: false` e sem aplicar o contrato de app Play.

## Sources

### Source Inventory

| Source | Path | Fingerprint | Purpose |
|---|---|---|---|

Nenhum pacote bruto fornecido pelo owner sob `plans/` foi usado nesta feature.
Os arquivos de projeto e produtos vizinhos consultados permanecem abaixo como
evidência complementar de sistema, não como fontes físicas do briefing.

### Complementary lineage evidence (non-canonical)

| ID | Evidence | Fingerprint | Purpose | Availability |
|---|---|---|---|---|
| EVID-001 | `manifest.json` | `sha256:728BA893DC7BA54F4F1671DD1E2F2C71294EA97B8BC29F7EAD46881E26817746` | Confirma nome/slug e `play_integration: false`. | preserved |
| EVID-002 | `../aioson-capture/.aioson/briefings/aioson-capture/briefings.md` | `sha256:F01C915E080E1D1F1C254701CABA3FC967D1609D276D36825209DB47DB1136FE` | Referência pedida pelo owner para tray, atalhos, baixa fricção, estados e independência. | preserved |
| EVID-003 | `../aioson-capture/.aioson/briefings/aioson-capture/expansion-scout.md` | `sha256:DB001F1CF18652D8F4F3F8C085947ABF8C0A7F665485ECFE081BEE2A94068E7F` | Referência de corte entre núcleo, gestão e expansões. | preserved |
| EVID-004 | `../../aioson-play/.aioson/docs/integrations/local-tts-integration.md` | `sha256:4A11AD295DBFA9B32D41BEC8944944A3703ED250E101EDC1BD7CEFF1494ACF41` | Contrato real do Kokoro local do Play e seus limites. | preserved |
| EVID-005 | `../../aioson-play/src-tauri/src/local_tts/model.rs` | `sha256:81E9625182D90A92FD5712C03D16080B8B479B5A1C60F894AFCD5AD937105226` | Confirma modelo, locale, vozes, manifest e checksums do provider atual. | preserved |
| EVID-006 | `../../aioson-play/src-tauri/src/voice_input.rs` | `sha256:0A9DEB6F9ECEE897669502FE305B70AB438B9A42CA4300695D933CB61B92E577` | Evidência do caminho Whisper local, áudio em RAM, modelos e shortcut usados no Play. | preserved |
| EVID-007 | `../../aioson-play/src-tauri/src/voice_stt_api.rs` | `sha256:6C99D2F92C8E7726EBE49DF668C8DF6892D9CAC792A2EBF6F0B52C4258995340` | Evidência do caminho STT remoto compatível com OpenAI e keyring. | preserved |

### Conversational and research evidence

- **CONV-001 — owner, 2026-08-09:** quer um aplicativo em Rust semelhante em agilidade ao AIOSON Capture para falar ideias, transformá-las em texto, copiar para terminais/outros lugares ou salvá-las em uma central organizada; também quer um atalho alternativo que leia o clipboard, peça a uma LLM uma explicação mais humana, mostre o texto e gere fala por TTS, possivelmente com Kokoro-82M-v1 como no Play.
- **CONV-002 — owner, 2026-08-09:** confirmou o slug `aioson-audiotext` e o destino canônico do briefing.
- **CONV-003 — owner, 2026-08-15:** autorizou acrescentar a ação explícita de inserir o texto revisado no campo que tinha foco, com fallback para clipboard.
- **RES-001:** `researchs/aioson-audiotext-desktop-feasibility/summary.md`, pesquisa com fontes primárias sobre Kokoro-82M, whisper.cpp e Tauri 2, consultada em 2026-08-09.

### Source Promise Map

| Promise | Source | Approved intent | State |
|---|---|---|---|
| PROM-001 | conversa CONV-001 | Criar um aplicativo desktop com núcleo em Rust. | required |
| PROM-002 | conversa CONV-001 | Capturar ideias faladas e transformá-las em texto utilizável. | required |
| PROM-003 | conversas CONV-001 e CONV-003 | Copiar a transcrição para terminal ou qualquer outro destino. | required |
| PROM-004 | conversa CONV-001 | Permitir salvar textos como diário/central de ideias. | required |
| PROM-005 | conversa CONV-001 | Categorizar, filtrar ou organizar ideias de forma inteligente. | required |
| PROM-006 | conversa CONV-001 | Considerar workspace ou board como formas possíveis de organização. | deferred |
| PROM-007 | conversa CONV-001 | Oferecer atalho alternativo configurável que use o texto atual do clipboard. | required |
| PROM-008 | conversa CONV-001 | Submeter o texto a uma LLM para gerar explicação mais próxima de uma pessoa. | required |
| PROM-009 | conversa CONV-001 | Mostrar ao usuário a explicação textual gerada. | required |
| PROM-010 | conversa CONV-001 | Transformar a explicação em áudio por TTS. | required |
| PROM-011 | conversa CONV-001 e pesquisa RES-001 | Avaliar Kokoro-82M-v1 ou serviço equivalente ao do Play sem presumir suporte pt-BR já pronto. | required |
| PROM-012 | conversa CONV-001 | Preservar experiência clean e rápida acionada por atalhos. | required |
| PROM-013 | conversa CONV-001 | Manter o produto standalone, sem aplicar o contrato de app AIOSON Play. | required |

## Additional files

- `.aioson/briefings/aioson-audiotext/solution-options.md` — quatro formas de produto e recomendação exploratória.
- `.aioson/briefings/aioson-audiotext/expansion-scout.md` — mapa de possibilidades, objetos, superfícies e cortes.
- `researchs/aioson-audiotext-desktop-feasibility/summary.md` — viabilidade e limites técnicos com fontes primárias e implementação local consultada.

## Open questions

### Decisões encerradas pelo owner — rodada 1

1. **Forma do V1:** biblioteca local única com busca, coleções, tags e ciclo de vida. Workspace/board fica adiado como possível visão futura dos mesmos itens.
2. **Plataforma:** Windows 11 first; macOS e Linux ficam fora do V1.
3. **Gesto de gravação:** toggle com Stop/Cancel explícitos. Push-to-talk não entra no V1.
4. **Retenção de áudio:** descarte após transcrição bem-sucedida, com Keep explícito por item.
5. **Clipboard externo:** preview e consentimento no primeiro uso de cada provider; trusted mode explícito, reversível e sem monitoramento contínuo.
6. **Providers:** `whisper.cpp` local para STT, endpoint LLM compatível configurado pelo usuário e spike Kokoro pt-BR; TTS externo é apenas fallback se o spike falhar.
7. **Direção visual:** aceitar o protótipo intent-first atual como contrato visual/interacional a ser congelado na aprovação.
8. **Runtime:** aplicativo desktop standalone em Rust; `web_app`/Node no contexto atual é defeito de setup e não autoriza integração Play.

### Decisões e pesquisas downstream

1. **[product-decision] Atalhos iniciais:** fixar combinações padrão sem conflito, mantendo remapeamento e recuperação via tray. O protótipo usa `Ctrl+Shift+Space` para Capturar e `Ctrl+Alt+E` para Explicar; Product pode preservar ou ajustar com evidência de conflito.
2. **[research-able] STT local:** escolher variante/modelo Whisper e integração sidecar/binding por precisão pt-BR, latência, RAM e packaging em Windows 11.
3. **[research-able] TTS pt-BR:** validar Kokoro-82M, vozes brasileiras e G2P no runtime Rust por comparação curta de qualidade, latência e licença; ativar fallback externo somente se falhar.
4. **[testable] Budgets de experiência:** medir p95 de abertura do overlay, Stop → texto e Explain → início da fala em perfis de hardware-alvo.
5. **[testable] Organização assistida:** medir aceitação/correção das sugestões de título e tags com ideias reais.
6. **[research-able] Distribuição:** escolher casca, installer, assinatura e atualização para Windows 11 standalone sem aplicar requisitos do AIOSON Play.

### Fora do escopo confirmado

Colaboração, sync em nuvem, mobile, macOS/Linux, reuniões longas, diarização, board/workspace no núcleo e agentes autônomos pertencem a ciclos futuros.
