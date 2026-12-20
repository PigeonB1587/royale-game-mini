package com.royalegamemini.app;

import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import moe.mivik.inputbox.InputBox;

public final class RoyaleActivity extends MainActivity {
    private static native void configureStorage(String files, String apk);

    @Override
    public void onCreate(Bundle state) {
        configureStorage(getFilesDir().getAbsolutePath(), getApplicationInfo().sourceDir);
        super.onCreate(state);
        InputBox.setActivity(this);

        // Miniquad's default layout adds system-bar padding back on API 30+.
        ViewGroup content = findViewById(android.R.id.content);
        View surfaceLayout = content.getChildAt(0);
        surfaceLayout.setOnApplyWindowInsetsListener((view, insets) -> insets);
        surfaceLayout.setPadding(0, 0, 0, 0);
    }

    @Override
    protected void onDestroy() {
        InputBox.clearActivity(this);
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) setFullScreen(true);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void setFullScreen(boolean fullscreen) {
        runOnUiThread(() -> applyFullscreen(fullscreen));
    }

    @SuppressWarnings("deprecation")
    private void applyFullscreen(boolean fullscreen) {
        Window window = getWindow();
        WindowManager.LayoutParams params = window.getAttributes();
        params.layoutInDisplayCutoutMode = fullscreen
            ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT;
        window.setAttributes(params);
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(!fullscreen);
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                controller.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                if (fullscreen) controller.hide(WindowInsets.Type.systemBars());
                else controller.show(WindowInsets.Type.systemBars());
            }
        } else {
            window.getDecorView().setSystemUiVisibility(fullscreen ?
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN |
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_FULLSCREEN |
                View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY : 0);
        }
    }
}
