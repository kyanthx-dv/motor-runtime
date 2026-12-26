#!/usr/bin/env bash
# Prova da exportação para APK (só no CI): `exportar BASE`, `conferir` e `emulador`, nesta ordem.
set -euo pipefail
P=examples/player_nativo/target/release/player
JOGOS=examples/player_nativo/jogos
PACOTE=com.veyra.prova_do_apk
SDK="${ANDROID_HOME:?}"
FERRAMENTAS="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
mkdir -p apks

exportar() { # pasta saída chave versão código
  "$P" --empacotar-apk "$1" "apks/$2.apk" --base "$BASE" --chave "$3" --pacote "$PACOTE" --nome 'Pão & Mel 2' --versao "$4" --codigo "$5"
}

# Um jogo que grava 7 moedas na primeira vez; o da versão 2 carrega o progresso, soma 100 e grava.
jogo() { # pasta script
  mkdir -p "$1/assets/scripts"
  echo "$2" > "$1/assets/scripts/a.luau"
  cat > "$1/cena.json" <<'J'
{"formato": 1, "estado": {"id_jogo": "prova", "salvar_ao_trocar": false, "vars": {"moedas": 0}, "persistir": ["moedas"], "scripts": ["scripts/a.luau"],
 "interface": [{"id": "t", "tipo": "texto", "texto": "Moedas: {moedas}", "ancora": "centro", "fonte": "motor/padrao.ttf", "tamanho": 60}]},
 "entidades": [{"id": 1, "nome": "q", "Transform": {"x": 400, "y": 120}, "Retangulo": {"w": 120, "h": 60, "cor": [90, 160, 250]}}]}
J
}

case "$1" in
  exportar)
    BASE="$2"
    D="$(mktemp -d)"
    jogo "$D/v1" "quando('comecar', function(e) if not e:tem_jogo_salvo() then jogo.moedas = 7 e:salvar_jogo() end end)"
    jogo "$D/v2" "quando('comecar', function(e) if jogo.moedas < 7 then e:carregar_jogo() return end jogo.moedas = jogo.moedas + 100 e:salvar_jogo() end)"
    exportar "$D/v1" v1 "$D/chave.pem" 1.0 1
    exportar "$D/v2" v2 "$D/chave.pem" 1.1 2
    exportar "$D/v2" outra-chave "$D/outra.pem" 1.2 3
    exportar "$JOGOS/chuva-de-estrelas" em-pe "$D/chave.pem" 1.0 1
    rm -rf "$D"
    ;;
  conferir)
    for a in v1 v2 outra-chave em-pe; do
      "$FERRAMENTAS/apksigner" verify --verbose --print-certs "apks/$a.apk" > "apks/$a.txt"
      grep -q 'v2 scheme.*: true' "apks/$a.txt"
      "$FERRAMENTAS/zipalign" -c -P 16 4 "apks/$a.apk"
      "$FERRAMENTAS/aapt2" dump badging "apks/$a.apk" >> "apks/$a.txt"
      grep -q "package: name='$PACOTE'" "apks/$a.txt"
      grep -q "application-label:'Pão & Mel 2'" "apks/$a.txt"
      grep -q "native-code: 'arm64-v8a' 'armeabi-v7a'" "apks/$a.txt"
    done
    grep -q "versionCode='2' versionName='1.1'" apks/v2.txt
    certificado() { grep 'certificate SHA-256' "apks/$1.txt"; }
    test "$(certificado v1)" = "$(certificado v2)"
    test "$(certificado v1)" != "$(certificado outra-chave)"
    orientacao() { "$FERRAMENTAS/aapt2" dump xmltree --file AndroidManifest.xml "apks/$1.apk" > m.txt; grep screenOrientation m.txt; }
    orientacao v1 | grep -q '=6$'
    orientacao em-pe | grep -q '=1$'
    cat apks/v1.txt
    ;;
  emulador)
    IMAGEM="system-images;android-34;google_apis;x86_64"
    GESTOR="$(ls -d "$SDK"/cmdline-tools/*/bin | sort -V | tail -1)"
    echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm4all.rules > /dev/null
    sudo udevadm control --reload-rules && sudo udevadm trigger --name-match=kvm
    set +o pipefail
    yes | "$GESTOR/sdkmanager" --install "$IMAGEM" emulator platform-tools > /dev/null
    set -o pipefail
    # O gestor e o emulador nem sempre procuram na mesma pasta.
    export ANDROID_AVD_HOME="$HOME/avd"
    mkdir -p "$ANDROID_AVD_HOME"
    echo no | "$GESTOR/avdmanager" create avd --force -n prova -k "$IMAGEM"
    ADB="$SDK/platform-tools/adb"
    "$SDK/emulator/emulator" -avd prova -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect > emulador.txt 2>&1 &
    timeout 420 "$ADB" wait-for-device shell 'while [ "$(getprop sys.boot_completed)" != 1 ]; do sleep 2; done' || { cat emulador.txt; exit 1; }
    "$ADB" root
    sleep 5
    "$ADB" wait-for-device
    abrir() {
      "$ADB" shell am start -W -n "$PACOTE/dev.motor.player.PlayerActivity"
      sleep 12
      "$ADB" exec-out screencap -p > "apks/tela-$1.png"
      "$ADB" shell pidof "$PACOTE" || { "$ADB" logcat -d | tail -150; echo "o jogo fechou"; exit 1; }
      "$ADB" shell am force-stop "$PACOTE"
    }
    salvo() { "$ADB" shell "find /data/data/$PACOTE -name '*.save.json' -exec cat {} +"; }
    "$ADB" install apks/v1.apk
    abrir v1
    salvo | tee apks/save-v1.txt | grep -q '"moedas":7'
    "$ADB" install -r apks/v2.apk
    abrir v2
    salvo | tee apks/save-v2.txt | grep -q '"moedas":107'
    # Com outra assinatura, ou com um número de versão menor, o Android recusa: é a regra que a exportação avisa.
    if "$ADB" install -r apks/outra-chave.apk; then echo "devia recusar outra chave"; exit 1; fi
    if "$ADB" install -r apks/v1.apk; then echo "devia recusar uma versão antiga"; exit 1; fi
    # As telas no registro, como no CI do editor.
    for t in v1 v2; do echo "IMG $t $(base64 -w0 "apks/tela-$t.png")"; done
    "$ADB" emu kill || true
    ;;
esac
