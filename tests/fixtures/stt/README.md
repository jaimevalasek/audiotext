# Fixtures de STT

## `silence-16k.wav` — presente

WAV 16 kHz, mono, 16-bit, 1,5 s de quase-silêncio. Serve **apenas** ao caminho
negativo: prova que o provider aceita o formato e reporta `silent_capture`.
Ele não valida qualidade pt-BR e não deve ser citado como tal.

## `pt_br_idea.wav` — **pendente do owner**

O plano exige escolher entre `ggml-small-q5_1` e `ggml-large-v3-turbo-q5_0`
medindo inteligibilidade e p95 num corpus pt-BR fixo, no hardware de
referência. Isso precisa de fala humana real — um arquivo sintético produziria
um número sem significado e uma falsa aprovação.

Grave e coloque aqui, com estas propriedades:

- formato: WAV, 16 kHz, mono, 16-bit PCM;
- duração: 20 a 60 segundos;
- conteúdo obrigatório, em pt-BR e fala natural:
  - prosa corrida (uma ideia de produto explicada);
  - pelo menos três termos técnicos (ex.: "endpoint", "checksum", "clipboard");
  - pelo menos dois números falados (ex.: "cento e vinte e oito", "2026");
  - pelo menos duas negações ("não é", "nunca deve");
- gravado com o microfone que será usado no dia a dia.

Grave também `pt_br_idea.expected.txt` com a transcrição correta escrita à mão.
É contra ela que a comparação das duas variantes é feita.

Enquanto este arquivo não existir, `selection.selected` em
`src-tauri/resources/providers/whisper.json` permanece `null` e o app usa a
menor variante como padrão — sem afirmar que ela passou em nenhum gate.
