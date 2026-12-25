package lab.widgets;
import android.app.PendingIntent;
import android.appwidget.*;
import android.content.*;
import android.widget.RemoteViews;
public class Counter extends AppWidgetProvider {
    static void show(Context c, int id) {
        int n = c.getSharedPreferences("taps", 0).getInt("" + id, 0);
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.counter);
        v.setTextViewText(R.id.text, "Taps " + n);
        Intent i = new Intent("lab.widgets.TAP").setClass(c, Counter.class).putExtra("id", id);
        v.setOnClickPendingIntent(R.id.text, PendingIntent.getBroadcast(c, id, i, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE));
        AppWidgetManager.getInstance(c).updateAppWidget(id, v);
    }
    @Override public void onReceive(Context c, Intent i) {
        if ("lab.widgets.TAP".equals(i.getAction())) {
            int id = i.getIntExtra("id", 0); SharedPreferences p = c.getSharedPreferences("taps", 0);
            p.edit().putInt("" + id, p.getInt("" + id, 0) + 1).commit();
            android.util.Log.i("LabWidget", "tap " + id); if (id > 0) show(c, id);
        } else super.onReceive(c, i);
    }
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) { for (int id : ids) show(c, id); }
}
