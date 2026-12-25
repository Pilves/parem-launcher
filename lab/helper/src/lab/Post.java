package lab;

import android.app.*;
import android.content.*;

/** Posts one notification that opens the app named in "open". */
public class Post extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) {
        String to = i.getStringExtra("open");
        NotificationManager m = c.getSystemService(NotificationManager.class);
        m.createNotificationChannel(new NotificationChannel("c", "Lab", NotificationManager.IMPORTANCE_DEFAULT));
        Intent go = new Intent(Intent.ACTION_MAIN).setClassName(to, "lab.Main").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        PendingIntent p = PendingIntent.getActivity(c, to.hashCode(), go, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        m.notify(1, new Notification.Builder(c, "c").setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle("Go to " + to).setContentText("Tap to open").setContentIntent(p).setAutoCancel(true).build());
    }
}
