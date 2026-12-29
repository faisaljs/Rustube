package io.github.faisaljs.rustube;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

/** Android lifecycle and notification callbacks for the native queue consumer. */
public final class DownloadService extends Service {
    static { System.loadLibrary("rustube"); }
    private static final int ACTIVE = 1, RESULT = 2;
    private static final String PROGRESS = "progress", RESULTS = "results";
    private final Handler main = new Handler(Looper.getMainLooper());
    private NotificationManager notifications;
    private PowerManager.WakeLock wake;
    private PendingIntent open, library;
    private int latest;
    private boolean running;
    private volatile boolean stopped;
    private native void drain();
    private native void command(long token, int action);

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public void onCreate() {
        super.onCreate();
        notifications = getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(new NotificationChannel(
                PROGRESS, "Download progress", NotificationManager.IMPORTANCE_LOW));
        notifications.createNotificationChannel(new NotificationChannel(
                RESULTS, "Queue results", NotificationManager.IMPORTANCE_DEFAULT));
        open = destination("QUEUE");
        library = destination("LIBRARY");
        wake = getSystemService(PowerManager.class).newWakeLock(
                PowerManager.PARTIAL_WAKE_LOCK, "Rustube:transfer");
        wake.setReferenceCounted(false);
    }

    private PendingIntent destination(String screen) {
        return PendingIntent.getActivity(this, 0, new Intent(this, RustubeActivity.class)
                .setAction("io.github.faisaljs.rustube." + screen)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_IMMUTABLE);
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        latest = startId;
        if (intent != null && intent.hasExtra("control")) {
            if (!running) {
                stopSelfResult(startId);
                return START_NOT_STICKY;
            }
            command(intent.getLongExtra("token", 0), intent.getIntExtra("control", 0));
        } else if (!running) {
            running = true;
            notifications.cancel(RESULT);
            startForeground(ACTIVE, progress("Rustube", "Preparing downloads…", 0).build(),
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
            wake.acquire(6L * 60 * 60 * 1000);
            runQueue(startId);
        }
        return START_NOT_STICKY;
    }

    // Multiple enqueues share one consumer. A start racing the last empty read
    // gets one more pass before the foreground service is allowed to stop.
    private void runQueue(final int startId) {
        new Thread(new Runnable() {
            @Override public void run() {
                try { drain(); }
                finally {
                    main.post(new Runnable() {
                        @Override public void run() {
                            if (stopped) return;
                            if (latest != startId) runQueue(latest);
                            else {
                                running = false;
                                if (stopSelfResult(startId)) stopForeground(STOP_FOREGROUND_REMOVE);
                            }
                        }
                    });
                }
            }
        }, "Rustube queue").start();
    }

    private Notification.Builder progress(String title, String text, int percent) {
        Notification.Builder b = new Notification.Builder(this, PROGRESS)
                .setSmallIcon(android.R.drawable.stat_sys_download).setContentIntent(open)
                .setVisibility(Notification.VISIBILITY_PRIVATE).setOnlyAlertOnce(true)
                .setCategory(Notification.CATEGORY_PROGRESS).setShowWhen(false).setOngoing(true)
                .setContentTitle(title).setContentText(text).setProgress(100, percent, percent == 0);
        if (Build.VERSION.SDK_INT >= 31) {
            b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        return b;
    }

    private Notification.Action action(String label, long token, int control) {
        Intent intent = new Intent(this, DownloadService.class)
                .setAction("rustube." + control + "." + token)
                .putExtra("token", token).putExtra("control", control);
        PendingIntent pi = PendingIntent.getService(this, control, intent,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_ONE_SHOT);
        return new Notification.Action.Builder(null, label, pi).build();
    }

    // Called by the native worker. Stale buttons only address their original job.
    private void showProgress(String title, String stage, int percent, long token,
                              int waiting, boolean held, boolean cancelable) {
        if (stopped || !notifications.areNotificationsEnabled()) return;
        if (waiting > 0) stage += " · " + waiting + (held ? " on hold" : " waiting");
        Notification.Builder b = progress(title, stage, percent);
        if (cancelable) b.addAction(action("Cancel current", token, 1));
        if (waiting > 0) b.addAction(action(held ? "Resume queue" : "Hold next", token, held ? 3 : 2));
        notifications.notify(ACTIVE, b.build());
    }

    private void showResult(String text, boolean success) {
        if (stopped || !notifications.areNotificationsEnabled()) return;
        notifications.notify(RESULT, new Notification.Builder(this, RESULTS)
                .setContentIntent(success ? library : open).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE)
                .setSmallIcon(android.R.drawable.stat_sys_download_done).setContentTitle("Rustube")
                .setContentText(text).setStyle(new Notification.BigTextStyle().bigText(text)).build());
    }

    @Override public void onTimeout(int startId, int type) {
        showResult("Android paused background downloads. Open Queue to restart.", false);
        stopped = true;
        stopSelf();
    }

    @Override public void onDestroy() {
        stopped = true;
        if (wake.isHeld()) wake.release();
        super.onDestroy();
    }
}
