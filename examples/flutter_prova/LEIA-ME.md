# flutter_prova

Prova mínima: cena nativa (runtime Rust por FFI) no Android, sem WebView. Não é o motor-app e não é o renderer final.
O CI gera o APK: `flutter create` (só no CI), copia `lib/` e `pubspec.yaml`, o overlay Kotlin (`android_overlay/`, tela
ligada + bateria/temperatura) e `libruntime_ffi.so` (arm64). Só `lib/`, `pubspec.yaml` e o overlay ficam no repositório.
Medição: toque em Iniciar com o aparelho frio e sem carregar; copie o resultado.
