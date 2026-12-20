package dev.motor.player;

import android.os.Bundle;
import android.view.View;
import org.libsdl.app.SDLActivity;

/** Diz ao SDL qual biblioteca nativa carregar (o player em Rust, sem Flutter) e mantém a tela em modo imersivo. */
public class PlayerActivity extends SDLActivity {
    @Override
    protected String[] getLibraries() {
        return new String[] { "hidapi", "SDL2", "player_nativo" };
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        esconderBarras();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        // Ao voltar de um diálogo ou do gesto de borda, as barras do sistema somem de novo.
        if (hasFocus) {
            esconderBarras();
        }
    }

    /** Tela cheia de verdade: sem barra de status (hora, bateria) nem de navegação; um deslize na borda as mostra um instante. */
    @SuppressWarnings("deprecation")
    private void esconderBarras() {
        getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
    }
}
