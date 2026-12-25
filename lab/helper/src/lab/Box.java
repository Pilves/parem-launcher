package lab;
import android.app.PendingIntent;
import android.appwidget.*;
import android.content.*;
import android.widget.RemoteViews;
public class Box extends AppWidgetProvider {
    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        for (int id : ids) {
            RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.box);
            v.setTextViewText(R.id.text, "Box widget");
            v.setOnClickPendingIntent(R.id.text, PendingIntent.getActivity(c, id, new Intent(c, Main.class).setAction("WIDGET"), PendingIntent.FLAG_IMMUTABLE));
            m.updateAppWidget(id, v);
        }
    }
}
