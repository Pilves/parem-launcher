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
}
