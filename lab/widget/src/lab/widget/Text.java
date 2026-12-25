package lab.widget;
import android.appwidget.*;
import android.content.*;
import android.widget.RemoteViews;
public class Text extends AppWidgetProvider {
    static int count;
    @Override public void onReceive(Context c, Intent i) {
        super.onReceive(c, i);
        if (!"lab.TICK".equals(i.getAction())) return;
        AppWidgetManager m = AppWidgetManager.getInstance(c);
        onUpdate(c, m, m.getAppWidgetIds(new ComponentName(c, getClass())));
    }
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        for (int id : ids) {
            RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.w);
            v.setTextViewText(R.id.t, getClass().getSimpleName() + " " + id + " tick " + count);
            fill(v); m.updateAppWidget(id, v);
        }
        count++;
    }
    void fill(RemoteViews v) {}
}
