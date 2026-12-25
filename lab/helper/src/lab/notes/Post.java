package lab.notes;
import android.app.*;
import android.content.*;
public class Post extends BroadcastReceiver {
  @Override public void onReceive(Context c, Intent i) {
    NotificationManager m = c.getSystemService(NotificationManager.class);
    m.createNotificationChannel(new NotificationChannel("notes", "Notes", NotificationManager.IMPORTANCE_HIGH));
    String title = i.getStringExtra("title");
    PendingIntent open = PendingIntent.getActivity(c, 0, new Intent(c, Main.class), PendingIntent.FLAG_IMMUTABLE);
    m.notify(i.getIntExtra("id", 1), new Notification.Builder(c, "notes").setSmallIcon(android.R.drawable.ic_menu_edit)
        .setContentTitle(title).setContentText("Text of " + title).setContentIntent(open).setAutoCancel(true).build());
  }
}
