package lab;

import android.app.Notification;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;

/** Tries another way to end holds early: group summaries first, then their children. */
public class Freer extends NotificationListenerService {
    static Freer live;
    @Override public void onListenerConnected() { live = this; }
    @Override public void onListenerDisconnected() { live = null; }

    static String free() {
        if (live == null) return "not connected";
        StringBuilder done = new StringBuilder("freed");
        for (int pass = 0; pass < 2; pass++)
            for (StatusBarNotification s : live.getSnoozedNotifications()) {
                boolean summary = (s.getNotification().flags & Notification.FLAG_GROUP_SUMMARY) != 0;
                if (summary == (pass == 0)) { live.snoozeNotification(s.getKey(), 1); done.append(' ').append(s.getId()); }
            }
        return done.toString();
    }

    /** Snoozes one item in the shade, as a person does there. For Android 10, which has no shell command for it. */
    static String snooze(String pkg, int id, int ms) {
        if (live == null) return "not connected";
        for (StatusBarNotification s : live.getActiveNotifications())
            if (s.getPackageName().equals(pkg) && s.getId() == id) { live.snoozeNotification(s.getKey(), ms); return "snoozed " + s.getKey(); }
        return "not in the shade";
    }
}
