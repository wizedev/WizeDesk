# WizeDesk para Windows

O WizeDesk é uma versão do RustDesk com ponteiro colaborativo, ajustes de áudio e distribuição portátil. Consulte a licença e os avisos do projeto na raiz.

## v0.5

- Executável portátil único para Windows, com ícone próprio e tela inicial simplificada.
- Botões para copiar o ID e a senha temporária. O botão **Atualizar** abre as Releases privadas.
- Ponteiro colaborativo e controle remoto de mouse e teclado liberado pelo Host por sessão no Windows.
- Menu de áudio com volume de 0% a 200% e seleção da saída local. O app tenta a saída padrão do Windows se a selecionada falhar.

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

O executável portátil é `target/release/portable/WizeDesk.exe`. O bundle intermediário do Flutter fica em `flutter/build/windows/x64/runner/Release`.

## Versões privadas

O botão **Atualizar** abre [as Releases do WizeDesk](https://github.com/wizedev/WizeDesk/releases) no navegador. Anexe o `WizeDesk.exe` portátil à versão correspondente, com uma tag como `wizedesk-v0.1.0`. Esse prefixo evita disparar os workflows de tags do RustDesk. Quem for baixar precisa estar conectado ao GitHub com acesso ao repositório privado.
