# flutter_prova

Prova mínima: cena nativa (runtime Rust por FFI) no Android, sem WebView. Não é o motor-app e não é o renderer final.
O CI gera o APK: `flutter create` (só no CI), copia `lib/` e `pubspec.yaml`, o overlay Kotlin (`android_overlay/`, tela
ligada + bateria/temperatura) e `libruntime_ffi.so` (arm64). Só `lib/`, `pubspec.yaml` e o overlay ficam no repositório.
Medição: toque em Iniciar com o aparelho frio e sem carregar; copie o resultado.

## Demo jogável (menu "Demo jogável")
Cena simples com entidades movendo, **acumulador de tempo** (`acc += dt_real; enquanto acc >= 1/60 { avancar; acc -= 1/60 }`),
dt fixo de 1/60 s e **limite de 4 passos por quadro**: se o aparelho ficar lento demais, o atraso excedente é descartado e o HUD mostra
"SATURADO" com a contagem. O HUD mostra entidades, FPS, tempo de quadro (p50/p95 dos últimos 120 quadros) e passos por quadro.
Botões 1000/5000/10000 recriam a cena (5000 e 10000 são só teste de estresse). A cena recomeça sozinha a cada 45 s.
Sem interpolação entre passos (pode haver degraus leves quando o FPS não é múltiplo de 60). Calibração de um toque: não foi necessária.
A "Medição completa" continua disponível no menu.
