package lab.widgets;
import android.app.PendingIntent;
import android.appwidget.*;
import android.content.*;
import android.net.Uri;
import android.widget.RemoteViews;
public class LongList extends AppWidgetProvider {
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        for (int id : ids) {
            RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.list);
            v.setRemoteAdapter(R.id.list, new Intent(c, Rows.class).setData(Uri.parse("lab://" + id)));
            Intent i = new Intent("lab.widgets.TAP").setClass(c, Counter.class);
            int mutable = android.os.Build.VERSION.SDK_INT >= 31 ? 1 << 25 : 0;
            v.setPendingIntentTemplate(R.id.list, PendingIntent.getBroadcast(c, 9000 + id, i, PendingIntent.FLAG_UPDATE_CURRENT | mutable));
            m.updateAppWidget(id, v);
        }
    }
}
