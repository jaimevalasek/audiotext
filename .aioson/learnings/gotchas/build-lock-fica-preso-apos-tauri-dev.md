---
title: O mutex do coordenador de build fica preso depois de um `tauri:dev`
scope: scripts/build-windows.ps1, npm run test:rust, npm run check:rust, npm run tauri:dev
---

# Sintoma

`npm run test:rust` (ou `check:rust`, `e2e`, `build:desktop`) fica parado sem
sair nada e sem consumir CPU. Nenhum processo `cargo` ou `rustc` existe, e
`src-tauri/target` não é escrito. Depois de 30 minutos o comando termina com
exit 3 e a mensagem "Another AudioText build is still running".

# Causa

`scripts/build-windows.ps1` serializa toda compilação com o mutex nomeado
`Local\aioson-audiotext-build`, esperando até 30 minutos por ele. O `-Task dev`
segura esse mutex durante toda a sessão de desenvolvimento — é o comportamento
correto, porque um `tauri dev` e um `cargo test` compilando juntos são
exatamente o que derruba a máquina de referência.

O problema é o encerramento. Fechar a *janela* do aplicativo não encerra o
`tauri dev`: a janela some, o processo do app sai, mas o PowerShell coordenador
continua vivo esperando o filho e o mutex continua tomado. A partir daí qualquer
verificação fica na fila atrás de um lock que não protege mais nada.

# Como confirmar

```powershell
Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" |
  Select-Object ProcessId, CommandLine |
  Where-Object { $_.CommandLine -match 'build-windows.ps1' }
```

Duas linhas com `build-windows.ps1`, uma delas `-Task dev`, e nenhum `cargo`
rodando: o `-Task dev` é o que está segurando.

# Solução

Encerrar a árvore de processos do `-Task dev` (no terminal onde ele foi
iniciado, `Ctrl+C`; ou `taskkill /PID <pid-do-dev> /T /F`).

Se isso acontecer **dentro** dos 30 minutos de espera, o comando que estava na
fila adquire o mutex sozinho e segue. Passados os 30 minutos ele desiste com
exit 3 e a mensagem "Another AudioText build is still running" — aí é preciso
rodar de novo depois de liberar o lock.

# Armadilha de diagnóstico: não canalize a verificação por `tail`

`npm run test:rust 2>&1 | tail -80` reporta o código de saída do `tail`, que é
sempre 0. Um `exit 3` do coordenador — ou um `exit 101` do cargo — chega como
sucesso a quem só olha o código. É exatamente a mesma classe de defeito que o
C-01 (o `Start-Process -PassThru` sem `.Handle`) já produziu dentro do script.

Rode o comando direto e leia a saída inteira, ou preserve o código com
`${PIPESTATUS[0]}`.

# O que não fazer

Não remover a espera pelo mutex, não reduzir os pisos de RAM/disco e não chamar
`cargo` direto para contornar. O lock não é burocracia: ele é o que impede duas
compilações Rust simultâneas de esgotar os 15,9 GiB da máquina. Um lock preso é
um `tauri dev` mal encerrado, não um defeito do coordenador.

# Custo de errar

Confundir a fila com "o build travou" leva a matar `cargo`/`rustc` no meio de um
link, ou a rodar `cargo test` direto — que, além de furar o controle, falha
sozinho porque `tauri::generate_context!` exige `../dist` no disco e só os
scripts `:inner` constroem o frontend antes.
