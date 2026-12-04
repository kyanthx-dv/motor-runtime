package dev.motor.player;

import org.libsdl.app.SDLActivity;

/** Só diz ao SDL qual biblioteca nativa carregar: o player em Rust (sem Flutter). */
public class PlayerActivity extends SDLActivity {
    @Override
    protected String[] getLibraries() {
        return new String[] { "hidapi", "SDL2", "player_nativo" };
    }
}
