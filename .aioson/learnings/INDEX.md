# Learnings — aioson-audiotext

Cada linha é um arquivo com um gotcha ou uma receita do projeto. Carregue um
arquivo só quando o título ou o escopo bater com o que você está tocando.

## Gotchas

- `gotchas/build-lock-fica-preso-apos-tauri-dev.md` — `test:rust`/`check:rust`
  ficam parados sem CPU porque um `tauri:dev` mal encerrado ainda segura o mutex
  de compilação única; a fila é o coordenador funcionando, não um travamento.
  Inclui a armadilha de canalizar a verificação por `tail` e perder o exit code.
- `gotchas/app-aberto-bloqueia-o-rebuild.md` — `build:desktop` falha com
  "Acesso negado (os error 5)" ao trocar o `.exe` porque o app continua aberto a
  partir de `target/release`; fechar a janela não basta, ele fica na bandeja.
