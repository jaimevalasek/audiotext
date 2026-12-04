---
slug: windows-console-release
status: done
owner: dev
created_at: 2026-09-08
source: direct-user-request
---

# AudioText 0.2.1 sem console

## Scope
Eliminar console ao abrir/processar áudio e entregar instalador Windows 0.2.1.

## Context selected
Contexto validado via CLI; context:brief Dev e must_load lidos. Simple Plan delimitado, workflow anterior preservado. Memória: coordenador obrigatório, uma compilação por vez. Learning de executável aberto bloqueando build lido; nenhum AudioText aberto no início desta rodada.

## Implementation intelligence
main.rs aplica windows_subsystem somente fora de debug; a instância entregue antes era debug. STT é o único subprocesso de produção e não define CREATE_NO_WINDOW. Reutilizar atributo Rust para todo Windows e creation_flags do Tokio para o sidecar. Versão sincronizada nos manifestos e registros raiz dos lockfiles, sem atualizar dependências. Empacotamento NSIS e promoção/hash pelo coordenador existente.

## Useful options considered
- Include now: subsistema gráfico em debug/release, sidecar sem console, versão 0.2.1, instalador local verificado e smoke do executável release.
- Defer: publicação, assinatura e atualização automática; não foram solicitadas.
- Escalate: nenhuma decisão pendente.

## Expected files
- Behavior: src-tauri/src/main.rs, src-tauri/src/providers/stt.rs.
- Support: package.json, package-lock.json, src-tauri/Cargo.toml, src-tauri/Cargo.lock, src-tauri/tauri.conf.json, este plano.

## Verification
typecheck e testes de captura existentes; test:rust, check:rust e build:desktop sequenciais pelo coordenador; verify:bundle, conferência do subsistema PE e versão, abertura normal do release verificando ausência de console. Smoke STT se disponível, sem alterar dados salvos. Instalador entregue em artifacts/windows/0.2.1. Revisão manual delimitada com delivery-assurance, sem alegar QA independente.

## Session state
Concluído. Typecheck e Vitest focado: 29/29 PASS. Testes Rust: 154 unitários e integrações habilitadas PASS. Fmt/Clippy all-targets PASS. Bundle 0.2.1 gerado e verificado; proprietário instalará o arquivo entregue.

## Entrega e validação final
- `artifacts/windows/0.2.1/AIOSON AudioText_0.2.1_x64-setup.exe`, 4,08 MiB. SHA-256: F1151D3C9A9A0FCDC1DBDCB0A5F70B093A5EEE457B598372ECDA05F01B01C065. `verify:bundle` PASS (PE, versão e hash). Assinatura não validada; artefato local, nenhuma publicação ou instalação executada.
- Release normal iniciado pelo ShellExecute no PID 6372: ProductVersion/FileVersion 0.2.1, subsistema PE 2, AttachConsole false/erro 6. Janela principal presente sem console.
- STT real pelo atalho: captura, transcrição e colagem em campo isolado, 7 → 129 caracteres; foco preservado. Primeiro smoke não observou inserção; repetição completa passou. O teste não avalia precisão linguística.
- Sidecar real, filho do release: PID 45308, AttachConsole true, GetConsoleWindow 0, visible false. Associação com console interno não equivale a janela visível; por isso a verificação foi completada com GetConsoleWindow/IsWindowVisible. O transcritor processou áudio normalmente. Não houve necessidade de outra alteração no código após o build.
- Fontes auxiliares: https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags e https://learn.microsoft.com/en-us/windows/console/getconsolewindow. CREATE_NO_WINDOW e existência de uma janela visual são verificações distintas da mera associação ao console.

## Evidências parciais
- Processo antigo 24756 abriu durante o build e bloqueou a substituição do debug. Executável foi renomeado no mesmo diretório para preservar a sessão; repetição do build passou. A instância anterior foi encerrada durante o trabalho.
- Probe nativo AttachConsole no processo antigo: true. No debug 0.2.1, iniciado normalmente via ShellExecute (sem ocultar janela), PID 49076: false, erro 6 (não possui console), janela AIOSON AudioText presente e subsistema PE 2 (Windows GUI). Confirma a correção do sintoma na entrada real, não apenas no código.
- Revisão manual em duas passagens: flags ficam nos limites de entrada/processo existentes; stdin/stdout/stderr, timeout e tratamento de falha do STT preservados; versões sincronizadas sem atualizar dependências. Instalador usa identidade e diretórios existentes. Nenhuma alteração em dados salvos ou política do antivírus.
