# WizeDesk para Windows

O WizeDesk é uma versão do RustDesk com ponteiro colaborativo, ajustes de áudio e distribuição portátil. Consulte a licença e os avisos do projeto na raiz.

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
cargo install flutter_rust_bridge_codegen --version 1.80.1 --features uuid --locked
flutter_rust_bridge_codegen --rust-input src/flutter_ffi.rs --dart-output flutter/lib/generated_bridge.dart --c-output flutter/macos/Runner/bridge_generated.h
python build.py --portable --flutter --hwcodec --vram
```

O executável portátil é `target/release/portable/WizeDesk.exe`. O bundle intermediário do Flutter fica em `flutter/build/windows/x64/runner/Release`.
