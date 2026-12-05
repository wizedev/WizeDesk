# WizeDesk para Windows

O WizeDesk é uma versão do RustDesk com ponteiro colaborativo, ajustes de áudio e distribuição portátil. Consulte a licença e os avisos do projeto na raiz.

## v0.5

- Executável portátil único para Windows, com ícone próprio e tela inicial simplificada.
- Botões para copiar o ID e a senha temporária. O botão **Atualizar** abre as Releases privadas.
- Ponteiro colaborativo e controle remoto de mouse e teclado liberado pelo Host por sessão no Windows.
- Menu de áudio com volume de 0% a 200% e seleção da saída local. O app tenta a saída padrão do Windows se a selecionada falhar.

## Acesso avançado e ponteiro na v0.5.3

O executável anterior exibia v5.0.3 por um erro de numeração.

O visitante solicita **Acesso avançado** na barra superior da sessão. O Host pode autorizar no cartão da conexão antes ou depois de liberar o controle comum. Reiniciar o computador, bloquear a entrada do Host e ativar a privacidade exigem as duas autorizações, controle remoto liberado e a permissão individual correspondente. Encerrar a sessão encerra a autorização.

Em **Estilo do ponteiro**, escolha **Clássica**, **Arredondada**, **Mão** ou **Angular**. O mesmo seletor está na tela inicial e ao lado do dedinho na barra da sessão. Em **Cores do degradê**, escolha as duas cores ou restaure o ciano. Use a v0.5.3 ou uma versão posterior nos dois PCs para ver as formas e o degradê no Host Windows.

## Checkout novo

Na raiz do repositório, inicialize a dependência na revisão fixada e aplique as adaptações do WizeDesk uma vez:

```powershell
git submodule update --init --recursive
$patch = (Resolve-Path docs/wizedesk-hbb-common.patch).Path
git -C libs/hbb_common apply --check $patch
git -C libs/hbb_common apply $patch
```

O patch contém o protocolo do ponteiro e o padrão de escala adaptada. O submódulo continua apontando para o commit original do RustDesk.

## Build

Partindo do checkout preparado e das dependências Windows descritas no README, gere a ponte Flutter com a versão indicada em `flutter/run.sh`:

```powershell
Push-Location flutter
flutter pub get
Pop-Location
cargo install flutter_rust_bridge_codegen --version 1.80.1 --features uuid --locked
flutter_rust_bridge_codegen --rust-input src/flutter_ffi.rs --dart-output flutter/lib/generated_bridge.dart --c-output flutter/macos/Runner/bridge_generated.h
python build.py --portable --flutter --hwcodec --vram
```

O executável portátil recebe o número da versão no nome, por exemplo `target/release/portable/WizeDesk-v0.5.4.exe`. O bundle intermediário do Flutter fica em `flutter/build/windows/x64/runner/Release`.

## Atualizações públicas a partir da v0.5.4

**Atualizar** consulta a release pública mais recente de `wizedev/WizeDesk` e mostra a barra de progresso abaixo do botão. **Reiniciar agora** aparece após o download e a verificação. O aplicativo aguarda o encerramento das sessões, substitui o executável no mesmo caminho e apaga a cópia anterior quando a nova interface confirma a inicialização.

Quem usa uma versão com convite ou um executável identificado como v5.0.3 ou v5.0.4 deve baixar a v0.5.4 manualmente uma vez. A partir da v0.5.4, o GitHub público é o canal padrão, com manifesto Ed25519 e SHA-256.

### Assinatura da versão

Na raiz do checkout, execute uma vez o comando abaixo. Preserve a chave privada ignorada pelo Git em `.wizedesk-release/ed25519-private.pem`. Os builds públicos do WizeDesk carregam apenas a chave pública.

```powershell
node tools/wizedesk-updates/release.mjs init
$env:WIZEDESK_UPDATE_PUBLIC_KEY = (Get-Content .wizedesk-release/ed25519-public.hex -Raw).Trim()
python build.py --portable --flutter --hwcodec --vram
node tools/wizedesk-updates/release.mjs sign 0.5.4 target/release/portable/WizeDesk-v0.5.4.exe
```

Publique `WizeDesk-v0.5.4.exe` e `wizedesk-update.json` como anexos de uma release estável marcada como mais recente no repositório público `wizedev/WizeDesk`. Use a tag `wizedesk-v0.5.4` para a versão `0.5.4`. O manifesto deve corresponder ao executável publicado.

### Compatibilidade com as versões por convite

1. Publique o Worker na sua conta Cloudflare com `npx wrangler deploy --config tools/wizedesk-updates/wrangler.toml`. O módulo `service.mjs` também pode ser usado em outro serviço Node.js com HTTPS na entrada, iniciando `node tools/wizedesk-updates/server.mjs`.
2. Configure `WIZEDESK_GITHUB_TOKEN` como segredo do serviço, com um token granular de leitura de **Contents** limitado a `wizedev/WizeDesk`.
3. Gere um convite por pessoa com `node tools/wizedesk-updates/release.mjs invite https://SEU-SERVICO`. Entregue o convite à pessoa e coloque apenas o digest emitido na lista JSON do segredo `WIZEDESK_INVITES`. Remover o digest revoga o acesso dessa pessoa.

O convidado cola o código no botão **Atualizar**. O WizeDesk guarda o convite com a proteção de credenciais do Windows e valida a assinatura Ed25519 e o SHA-256 antes de instalar. Para testar o serviço localmente, execute `node --test tools/wizedesk-updates/service.test.mjs`.
