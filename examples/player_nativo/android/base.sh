#!/usr/bin/env bash
# Faz o APK-base: o player com as duas arquiteturas e sem jogo, por assinar. O `player --empacotar-apk` põe lá o jogo.
# Uso: base.sh SAIDA.apk   (precisa do NDK, do SDK, de gradle, de java 17 e de rustup com os alvos do Android)
set -euo pipefail
SAIDA="$(realpath -m "${1:?uso: base.sh SAIDA.apk}")"
AQUI="$(cd "$(dirname "$0")" && pwd)"
PLAYER="$(dirname "$AQUI")"
SDL_VERSAO="2.30.9"
ABIS="${ABIS:-arm64-v8a armeabi-v7a}"   # o CI junta x86_64 para o emulador
NDK="${ANDROID_NDK_LATEST_HOME:-${ANDROID_NDK_HOME:-$ANDROID_NDK_ROOT}}"
BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
OBRA="$PLAYER/target/apk-base"
rm -rf "$OBRA"
mkdir -p "$OBRA"
curl -fsSL "https://github.com/libsdl-org/SDL/releases/download/release-${SDL_VERSAO}/SDL2-${SDL_VERSAO}.tar.gz" | tar xz -C "$OBRA"
SDL="$OBRA/SDL2-${SDL_VERSAO}"
# Numa cópia: o projeto do repositório fica como está.
cp -r "$AQUI" "$OBRA/android"
A="$OBRA/android/app/src/main"
"$NDK/ndk-build" NDK_PROJECT_PATH=null APP_BUILD_SCRIPT="$SDL/Android.mk" APP_PLATFORM=android-24 \
  APP_ABI="$ABIS" APP_SUPPORT_FLEXIBLE_PAGE_SIZES=true NDK_OUT="$OBRA/ndkout" NDK_LIBS_OUT="$OBRA/ndklibs" -j"$(nproc)"
for abi in $ABIS; do
  case "$abi" in
    arm64-v8a) alvo=aarch64-linux-android; clang=aarch64-linux-android24-clang ;;
    armeabi-v7a) alvo=armv7-linux-androideabi; clang=armv7a-linux-androideabi24-clang ;;
    x86_64) alvo=x86_64-linux-android; clang=x86_64-linux-android24-clang ;;
    *) echo "arquitetura desconhecida: $abi" >&2; exit 1 ;;
  esac
  rustup target add "$alvo"
  var=$(echo "$alvo" | tr 'a-z-' 'A-Z_')
  alvo_=$(echo "$alvo" | tr '-' '_')
  # `max-page-size`: aparelhos novos têm páginas de 16 KB e recusam bibliotecas de 4 KB.
  env "CARGO_TARGET_${var}_LINKER=$BIN/$clang" "CC_${alvo_}=$BIN/$clang" "CXX_${alvo_}=$BIN/$clang++" "AR_${alvo_}=$BIN/llvm-ar" \
    CXXSTDLIB=c++_static CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 RUSTFLAGS="-L native=$OBRA/ndklibs/$abi -C link-arg=-lc++abi -C link-arg=-Wl,-z,max-page-size=16384" \
    cargo build --locked --release --manifest-path "$PLAYER/Cargo.toml" --lib --target "$alvo"
  mkdir -p "$A/jniLibs/$abi"
  cp "$OBRA/ndklibs/$abi/libSDL2.so" "$A/jniLibs/$abi/"
  "$BIN/llvm-strip" -o "$A/jniLibs/$abi/libplayer_nativo.so" "$PLAYER/target/$alvo/release/libplayer_nativo.so"
  "$BIN/llvm-nm" -D --defined-only "$A/jniLibs/$abi/libplayer_nativo.so" > "$OBRA/simbolos.txt"
  grep -q " SDL_main" "$OBRA/simbolos.txt"
done
mkdir -p "$A/java/org/libsdl/app"
cp "$SDL"/android-project/app/src/main/java/org/libsdl/app/*.java "$A/java/org/libsdl/app/"
# Um PNG em cada densidade só para o lugar existir: quem exporta troca-os.
for d in mdpi hdpi xhdpi xxhdpi xxxhdpi; do
  mkdir -p "$A/res/mipmap-$d"
  cp "$AQUI/icone-padrao.png" "$A/res/mipmap-$d/ic_launcher.png"
done
# Os textos que `src/apk` procura (BASE_PACOTE, BASE_NOME, BASE_VERSAO).
sed -i "s/applicationId '[^']*'/applicationId 'dev.veyra.base'/; s/versionName '[^']*'/versionName 'VEYRA_VERSAO'/" "$OBRA/android/app/build.gradle"
sed -i 's/android:label="[^"]*"/android:label="VEYRA_NOME_DO_JOGO"/' "$A/AndroidManifest.xml"
# Os nomes dos arquivos em `res/` têm de ficar inteiros: é por eles que o ícone é trocado.
echo 'android.enableResourceOptimizations=false' >> "$OBRA/android/gradle.properties"
# Bibliotecas comprimidas dentro do APK: menos de metade para baixar (o Android abre-as ao instalar).
sed -i "s/^android {/android {\n    packaging { jniLibs { useLegacyPackaging true } }/" "$OBRA/android/app/build.gradle"
grep -q useLegacyPackaging "$OBRA/android/app/build.gradle"
cd "$OBRA/android"
gradle --no-daemon assembleRelease
mkdir -p "$(dirname "$SAIDA")"
cp app/build/outputs/apk/release/app-release.apk "$SAIDA"
ls -l "$SAIDA"
