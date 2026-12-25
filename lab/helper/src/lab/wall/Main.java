package lab.wall;

import android.app.*;
import android.content.Intent;
import android.content.pm.*;
import android.graphics.drawable.Icon;
import android.os.Bundle;

/** Posts a notification, or asks the launcher to pin a labelled shortcut. */
public class Main extends Activity {
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (getIntent().getBooleanExtra("pin", false)) {
            ShortcutManager shortcuts = getSystemService(ShortcutManager.class);
            shortcuts.requestPinShortcut(new ShortcutInfo.Builder(this, "one").setShortLabel("Lab label")
                .setIcon(Icon.createWithResource("android", android.R.drawable.sym_def_app_icon))
                .setIntent(new Intent(Intent.ACTION_MAIN).setClass(this, Main.class)).build(), null);
        }
        if (getIntent().getBooleanExtra("post", false)) {
            NotificationManager manager = getSystemService(NotificationManager.class);
            manager.createNotificationChannel(new NotificationChannel("a", "Alerts", NotificationManager.IMPORTANCE_HIGH));
            manager.notify((int) (System.currentTimeMillis() / 1000), new Notification.Builder(this, "a")
                .setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle("Test").setContentText("Test").build());
            finish();
        }
    }
}
