package io.github.faisaljs.rustube;

import android.Manifest;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Build;
import android.provider.Settings;

/** The native window is singleTask. A second share must reach the existing UI. */
public final class RustubeActivity extends NativeActivity {
    static { System.loadLibrary("rustube"); }
    private native void receive();
    private native void stopUi();

    @Override protected void onDestroy() {
        // NativeActivity waits in super.onDestroy() for android_main to return.
        // Tell the Rust loop to leave before that wait, even with no surface.
        stopUi();
        super.onDestroy();
        // winit 0.30 permits one event loop per process. This process owns
        // only the window. DownloadService runs independently in :downloads.
        System.exit(0);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        receive();
    }

    // Called by Rust after committing a new batch, never just for opening a link.
    public void startDownloads() {
        startForegroundService(new Intent(this, DownloadService.class));
        if (Build.VERSION.SDK_INT < 33) return;
        runOnUiThread(new Runnable() {
            @Override public void run() {
                SharedPreferences prefs = getPreferences(MODE_PRIVATE);
                if (prefs.getBoolean("asked", false) || isFinishing() || isDestroyed()) return;
                prefs.edit().putBoolean("asked", true).apply();
                if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                        != PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 1);
                }
            }
        });
    }

    public void notificationSettings() {
        startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName()));
    }
}
