package lab;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Person;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.util.Log;
import java.util.Collections;

/** am broadcast -n lab.chat/lab.Post --ei id 1 --es title Ann --el when 1700000000000 ... */
public class Post extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) {
        if (i.getBooleanExtra("free", false)) { setResultData(Freer.free()); return; }
        if (i.hasExtra("snooze")) { setResultData(Freer.snooze(i.getStringExtra("app"), i.getIntExtra("id", 0), i.getIntExtra("snooze", 0))); return; }
        try { run(c, i); setResultData("posted"); }
        catch (Throwable t) { Log.e("LabPost", "failed", t); setResultData("failed " + t); }
    }

    private static void run(Context c, Intent i) {
        NotificationManager m = c.getSystemService(NotificationManager.class);
        int id = i.getIntExtra("id", 1);
        if (i.getBooleanExtra("cancel", false)) { m.cancel(id); return; }
        for (String[] ch : new String[][] {{"high", "4"}, {"normal", "3"}, {"low", "2"}})
            m.createNotificationChannel(new NotificationChannel(ch[0], "Lab " + ch[0], Integer.parseInt(ch[1])));
        int many = i.getIntExtra("many", 1);
        for (int n = 0; n < many; n++) one(c, i, m, id + n, many > 1 ? " " + (n + 1) : "");
        // The way chat and mail apps do it: every message comes with its group summary.
        if (i.getBooleanExtra("sum", false)) m.notify(i.getIntExtra("sumid", 100), new Notification.Builder(c, i.hasExtra("ch") ? i.getStringExtra("ch") : "high")
            .setSmallIcon(android.R.drawable.stat_notify_chat).setContentTitle("Summary").setContentText("New messages")
            .setGroup(i.getStringExtra("group")).setGroupSummary(true).setAutoCancel(true)
            .setGroupAlertBehavior(Notification.GROUP_ALERT_CHILDREN).setWhen(i.getLongExtra("when", System.currentTimeMillis())).build());
    }

    private static Bitmap dot() {
        Bitmap b = Bitmap.createBitmap(96, 96, Bitmap.Config.ARGB_8888); b.eraseColor(0xff3366aa); return b;
    }

    private static void one(Context c, Intent i, NotificationManager m, int id, String suffix) {
        String title = i.getStringExtra("title"), style = i.getStringExtra("style"), group = i.getStringExtra("group");
        if (title == null) title = "Untitled"; title = title.replace('_', ' ') + suffix;
        if (style == null) style = "";
        String text = i.getStringExtra("text"); text = text == null ? "Text of " + title : text.replace('_', ' ');
        String channel = i.getStringExtra("ch");
        Intent open = new Intent(c, Main.class).putExtra("title", title).putExtra("id", id)
            .putExtra("read", i.getBooleanExtra("read", false)).setAction("open" + id);
        PendingIntent tap = PendingIntent.getActivity(c, id, open, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder b = new Notification.Builder(c, channel == null ? "high" : channel)
            .setSmallIcon(android.R.drawable.stat_notify_chat).setContentTitle(title).setContentText(text).setAutoCancel(true);
        if (!i.getBooleanExtra("notap", false)) b.setContentIntent(tap);
        long when = i.getLongExtra("when", 0);
        if (when != 0) b.setWhen(when).setShowWhen(true);
        if (i.getStringExtra("cat") != null) b.setCategory(i.getStringExtra("cat"));
        if (group != null) b.setGroup(group).setGroupSummary(i.getBooleanExtra("summary", false));
        if (i.getBooleanExtra("ongoing", false)) b.setOngoing(true);
        if (i.getBooleanExtra("once", false)) b.setOnlyAlertOnce(true);
        if (i.hasExtra("progress")) b.setProgress(100, i.getIntExtra("progress", 0), false);
        if (style.equals("chat")) {
            Person p = new Person.Builder().setName(title).setKey(title).build();
            String sid = "s" + id;
            ShortcutInfo.Builder s = new ShortcutInfo.Builder(c, sid).setShortLabel(title).setPerson(p).setLongLived(true)
                .setIcon(Icon.createWithBitmap(dot()))
                .setIntent(new Intent(c, Main.class).setAction(Intent.ACTION_VIEW));
            ShortcutManager sm = c.getSystemService(ShortcutManager.class);
            sm.addDynamicShortcuts(Collections.singletonList(s.build()));
            b.setShortcutId(sid).setCategory(Notification.CATEGORY_MESSAGE)
                .setStyle(new Notification.MessagingStyle(new Person.Builder().setName("Me").build())
                    .addMessage(text, when != 0 ? when : System.currentTimeMillis(), p));
        } else if (style.equals("call") && Build.VERSION.SDK_INT >= 31) {
            b.setCategory(Notification.CATEGORY_CALL).setFullScreenIntent(tap, true)
                .setStyle(Notification.CallStyle.forIncomingCall(new Person.Builder().setName(title).build(), tap, tap));
        } else if (style.equals("inbox")) {
            b.setStyle(new Notification.InboxStyle().addLine("First line").addLine("Second line"));
        }
        m.notify(id, b.build());
    }
}
