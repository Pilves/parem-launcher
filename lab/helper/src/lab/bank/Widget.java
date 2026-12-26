package lab.bank;
import android.appwidget.*;
import android.content.Context;
import android.widget.RemoteViews;
public class Widget extends AppWidgetProvider {
  String name() { return "OLD BOARD "; }
  @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
    for (int id : ids) {
      RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.board);
      v.setTextViewText(R.id.text, name() + id);
      m.updateAppWidget(id, v);
    }
  }
}
