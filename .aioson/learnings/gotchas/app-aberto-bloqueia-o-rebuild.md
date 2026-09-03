---
title: O aplicativo aberto bloqueia o rebuild com "Acesso negado (os error 5)"
scope: npm run build:desktop, npm run tauri:dev, src-tauri/target/release
---

# Sintoma

`npm run build:desktop` compila normalmente e falha no fim, ao trocar o binário:

```
   Compiling aioson-audiotext v0.1.0
error: failed to remove file `...\src-tauri\target\release\aioson-audiotext.exe`

Caused by:
  Acesso negado. (os error 5)
failed to build app: failed to build app
```

Não é falta de RAM, não é o mutex do coordenador e não é permissão de usuário: o
build chega a rodar.

# Causa

Uma instância do aplicativo está aberta **a partir do diretório de build**
(`src-tauri\target\release\aioson-audiotext.exe`), normalmente porque alguém
executou o binário direto depois de um bundle anterior. O Windows mantém o
arquivo travado enquanto o processo vive, e o cargo não consegue substituí-lo.

Fechar a janela não resolve: `desktop::attach_window_behaviour` intercepta
`CloseRequested`, cancela o fechamento e apenas esconde a janela. O aplicativo
continua residente na bandeja — e continua segurando o `.exe`.

O binário **instalado** (`%LOCALAPPDATA%\...\AIOSON AudioText.exe`) não causa
isso; só o que roda de dentro de `target\`.

# Como confirmar

```powershell
Get-Process | Where-Object { $_.ProcessName -like '*audiotext*' } |
  Select-Object Id, ProcessName, Path
```

Se o `Path` apontar para `target\release`, é esse processo.

# Solução

Encerrar de verdade, não fechar a janela:

- pelo aplicativo: ícone da bandeja → **Sair** (o único caminho que chama
  `app_exit`); ou
- `Stop-Process -Id <pid> -Force`.

Um `Stop-Process` interrompe uma gravação em andamento sem liberar o WAV
temporário; prefira a bandeja quando houver captura ativa.

# Armadilha de diagnóstico

`npm run build:desktop 2>&1 | tail -30` devolve o código de saída do `tail`, que
é 0 — o build falha e parece ter passado. Mesma classe de erro descrita em
[`build-lock-fica-preso-apos-tauri-dev.md`](build-lock-fica-preso-apos-tauri-dev.md).
Rode direto, ou redirecione para um arquivo e leia `$?`.

# Custo de errar

Sem identificar o processo, o sintoma parece corrupção de `target\` e o reflexo é
`cargo clean` — que joga fora 1 GiB de artefatos e transforma um build de 8
minutos em um de 25, sem tocar na causa.
