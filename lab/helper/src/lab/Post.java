package lab;
import android.app.*;
import android.content.*;
/** am broadcast -n lab.target/lab.Post --ei id 1 */
public class Post extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) {
        NotificationManager m = c.getSystemService(NotificationManager.class);
        m.createNotificationChannel(new NotificationChannel("n", "Lab", 4));
        int id = i.getIntExtra("id", 1);
        m.notify(id, new Notification.Builder(c, "n").setSmallIcon(android.R.drawable.stat_notify_chat).setContentTitle("Note " + id)
            .setContentText("Text").setAutoCancel(true).setContentIntent(PendingIntent.getActivity(c, id,
                new Intent(c, Main.class).setAction("NOTE"), PendingIntent.FLAG_IMMUTABLE)).build());
        setResultData("posted");
    }
}
